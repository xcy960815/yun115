use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex as AsyncMutex, watch};
use uuid::Uuid;

use crate::clock::now_ms;
use crate::error::CoreError;
use crate::http::{
    DEVICE_CODE_URL, DEVICE_TOKEN_URL, HttpClient, QRCODE_STATUS_URL, REFRESH_TOKEN_URL,
    STATUS_TIMEOUT, read_envelope, unwrap_envelope,
};
use crate::json;
use crate::keychain;
use crate::user::{UserInfo, get_user_info};

const LOGIN_TTL: Duration = Duration::from_secs(5 * 60);
const REFRESH_MARGIN_MS: i64 = 60_000;
const REFRESH_THROTTLE: Duration = Duration::from_secs(10);
const MAX_TOKEN_LENGTH: usize = 8192;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    app_id: String,
    access_token: String,
    refresh_token: String,
    expires_at: i64,
}

impl Session {
    fn needs_refresh(&self) -> bool {
        self.expires_at <= now_ms().saturating_add(REFRESH_MARGIN_MS)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedAccount {
    id: String,
    app_id: String,
    user_id: Option<String>,
    user_name: Option<String>,
    session: Option<Session>,
    #[serde(default)]
    legacy_data: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountVault {
    version: u32,
    active_account_id: Option<String>,
    accounts: Vec<SavedAccount>,
}

impl Default for AccountVault {
    fn default() -> Self {
        Self {
            version: 2,
            active_account_id: None,
            accounts: Vec::new(),
        }
    }
}

/// 沿用原钥匙串条目，账号、凭证及当前选择一次写入，避免半更新。
trait SessionStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, CoreError>;
    fn save(&self, raw: &str) -> Result<(), CoreError>;
}

struct SystemSessionStore;
impl SessionStore for SystemSessionStore {
    fn load(&self) -> Result<Option<String>, CoreError> {
        keychain::load_auth_session().map_err(|_| CoreError::KEYCHAIN)
    }
    fn save(&self, raw: &str) -> Result<(), CoreError> {
        keychain::save_auth_session(raw).map_err(|_| CoreError::KEYCHAIN)
    }
}

#[cfg(test)]
#[derive(Default)]
struct MemorySessionStore {
    raw: Mutex<Option<String>>,
    fail_save: std::sync::atomic::AtomicBool,
}
#[cfg(test)]
impl SessionStore for MemorySessionStore {
    fn load(&self) -> Result<Option<String>, CoreError> {
        Ok(self.raw.lock().unwrap().clone())
    }
    fn save(&self, raw: &str) -> Result<(), CoreError> {
        if self.fail_save.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(CoreError::KEYCHAIN);
        }
        *self.raw.lock().unwrap() = Some(raw.to_owned());
        Ok(())
    }
}

#[derive(Clone)]
struct DeviceCode {
    uid: String,
    time: i64,
    qrcode: String,
    sign: String,
    verifier: String,
}

#[derive(Clone)]
struct PendingLogin {
    id: u64,
    generation: u64,
    app_id: String,
    device: DeviceCode,
    cancel: watch::Sender<bool>,
    canceled: watch::Receiver<bool>,
    deadline: Instant,
}

struct AuthState {
    vault: AccountVault,
    restored: bool,
    generation: u64,
    pending: Option<PendingLogin>,
    next_login_id: u64,
    last_refresh_at: HashMap<String, Instant>,
}

#[derive(Debug, PartialEq, Eq)]
enum DeviceStatus {
    Waiting,
    Scanned,
    Confirmed,
    Canceled,
    Expired,
}
struct TokenPair {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginChallenge {
    pub login_id: u64,
    pub qr_data_url: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginStatus {
    Waiting,
    Scanned,
    Authenticated,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub authenticated: bool,
    pub active_account_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub current: bool,
    pub needs_login: bool,
}

#[derive(Clone)]
pub(crate) struct AccountContext {
    pub id: String,
    pub legacy_data: bool,
}

pub struct AuthManager {
    http: HttpClient,
    app_id: Arc<String>,
    state: Arc<Mutex<AuthState>>,
    refresh_lock: Arc<AsyncMutex<()>>,
    store: Arc<dyn SessionStore>,
    /// 传输管理器绑定账号，而不跟随前台当前账号改变。
    scope: Option<AccountContext>,
}

impl AuthManager {
    pub fn new(http: HttpClient, app_id: String) -> Self {
        Self::with_store(http, app_id, Arc::new(SystemSessionStore))
    }

    fn with_store(http: HttpClient, app_id: String, store: Arc<dyn SessionStore>) -> Self {
        Self {
            http,
            app_id: Arc::new(app_id),
            state: Arc::new(Mutex::new(AuthState {
                vault: AccountVault::default(),
                restored: false,
                generation: 0,
                pending: None,
                next_login_id: 1,
                last_refresh_at: HashMap::new(),
            })),
            refresh_lock: Arc::new(AsyncMutex::new(())),
            store,
            scope: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn new_test(http: HttpClient, app_id: String) -> Self {
        Self::with_store(http, app_id, Arc::new(MemorySessionStore::default()))
    }

    pub(crate) fn for_account(&self, account: AccountContext) -> Self {
        Self {
            http: self.http.clone(),
            app_id: self.app_id.clone(),
            state: self.state.clone(),
            refresh_lock: self.refresh_lock.clone(),
            store: self.store.clone(),
            scope: Some(account),
        }
    }

    pub(crate) fn task_scope(&self) -> Option<&str> {
        self.scope
            .as_ref()
            .filter(|a| !a.legacy_data)
            .map(|a| a.id.as_str())
    }

    fn selected<'a>(&self, state: &'a AuthState) -> Option<&'a SavedAccount> {
        let id = self
            .scope
            .as_ref()
            .map(|a| a.id.as_str())
            .or(state.vault.active_account_id.as_deref())?;
        let app_id = self.app_id();
        state
            .vault
            .accounts
            .iter()
            .find(|a| a.id == id && a.app_id == app_id)
    }

    fn commit(&self, state: &mut AuthState, vault: AccountVault) -> Result<(), CoreError> {
        let raw = serde_json::to_string(&vault).map_err(|_| CoreError::KEYCHAIN)?;
        self.store.save(&raw)?;
        state.vault = vault;
        Ok(())
    }

    pub fn ensure_restored(&self) -> Result<bool, CoreError> {
        let app_id = self.app_id();
        if app_id.is_empty() {
            return Ok(false);
        }
        let mut state = self.lock_state();
        if !state.restored {
            let raw = self.store.load()?;
            let mut vault = match raw.as_deref() {
                None => AccountVault::default(),
                Some(raw) => decode_vault(raw)?,
            };
            // 不因更换 app_id 自动激活其他应用身份下的会话。
            if vault.active_account_id.as_ref().is_some_and(|id| {
                !vault
                    .accounts
                    .iter()
                    .any(|a| &a.id == id && a.app_id == app_id)
            }) {
                vault.active_account_id = None;
            }
            let serialized = serde_json::to_string(&vault).map_err(|_| CoreError::KEYCHAIN)?;
            if raw.as_ref().is_some_and(|raw| raw != &serialized) {
                self.store.save(&serialized)?;
            }
            state.vault = vault;
            state.restored = true;
        }
        Ok(self.selected(&state).is_some_and(|a| a.session.is_some()))
    }

    pub fn status(&self) -> Result<AuthStatus, CoreError> {
        let authenticated = self.ensure_restored()?;
        let state = self.lock_state();
        Ok(AuthStatus {
            authenticated,
            active_account_id: self
                .selected(&state)
                .filter(|a| a.session.is_some())
                .map(|a| a.id.clone()),
        })
    }

    pub(crate) fn account_context(&self) -> Result<AccountContext, CoreError> {
        self.ensure_restored()?;
        self.selected(&self.lock_state())
            .filter(|a| a.session.is_some())
            .map(|a| AccountContext {
                id: a.id.clone(),
                legacy_data: a.legacy_data,
            })
            .ok_or(CoreError::AUTH_REQUIRED)
    }

    pub fn accounts(&self) -> Result<Vec<AccountView>, CoreError> {
        self.ensure_restored()?;
        let state = self.lock_state();
        let app_id = self.app_id();
        Ok(state
            .vault
            .accounts
            .iter()
            .filter(|a| a.app_id == app_id)
            .map(|a| AccountView {
                id: a.id.clone(),
                user_id: a.user_id.clone(),
                user_name: a.user_name.clone(),
                current: state.vault.active_account_id.as_deref() == Some(a.id.as_str())
                    && a.session.is_some(),
                needs_login: a.session.is_none(),
            })
            .collect())
    }

    pub async fn switch_account(&self, account_id: &str) -> Result<(), CoreError> {
        self.ensure_restored()?;
        let (target, generation) = {
            let state = self.lock_state();
            let target = state
                .vault
                .accounts
                .iter()
                .find(|a| a.id == account_id && a.app_id == self.app_id())
                .ok_or(CoreError::ACCOUNT_UNKNOWN)?;
            if target.session.is_none() {
                return Err(CoreError::AUTH_REQUIRED);
            }
            (
                AccountContext {
                    id: target.id.clone(),
                    legacy_data: target.legacy_data,
                },
                state.generation,
            )
        };
        // 已到刷新窗口的目标账号先刷新；失败时保留原选择，不启动它的恢复任务。
        self.for_account(target).access_token().await?;
        let mut state = self.lock_state();
        if state.generation != generation {
            return Err(CoreError::AUTH_CANCELLED);
        }
        if !state
            .vault
            .accounts
            .iter()
            .any(|a| a.id == account_id && a.session.is_some())
        {
            return Err(CoreError::AUTH_REQUIRED);
        }
        let mut vault = state.vault.clone();
        vault.active_account_id = Some(account_id.to_owned());
        self.commit(&mut state, vault)?;
        Self::cancel_pending(&mut state);
        state.generation = state.generation.saturating_add(1);
        Ok(())
    }

    pub async fn start_login(&self) -> Result<LoginChallenge, CoreError> {
        self.ensure_restored()?;
        let app_id = self.app_id();
        if app_id.is_empty() {
            return Err(CoreError::INVALID_APP_ID);
        }
        // 先预留这一轮，迟到的二维码请求不能取消更新的一轮。
        let generation = {
            let mut state = self.lock_state();
            Self::cancel_pending(&mut state);
            state.generation = state.generation.saturating_add(1);
            state.generation
        };
        // 旧单账号记录没有用户 ID；添加账号前先识别，重复扫码可更新原账号。
        let unidentified = self
            .selected(&self.lock_state())
            .is_some_and(|a| a.user_id.is_none() && a.session.is_some());
        if unidentified {
            match self.access_token().await {
                Ok(token) => match get_user_info(&self.http, &token).await {
                    Ok(info) => self.remember_user_info(&token, &info)?,
                    Err(error) if error == CoreError::AUTH_EXPIRED => {
                        self.invalidate_token(&token)?
                    }
                    Err(error) => return Err(error),
                },
                Err(error)
                    if error == CoreError::AUTH_REQUIRED || error == CoreError::AUTH_EXPIRED => {}
                Err(error) => return Err(error),
            }
        }
        let verifier = generate_code_verifier();
        let challenge = code_challenge(&verifier);
        let response = self
            .http
            .post_form(
                DEVICE_CODE_URL,
                &[
                    ("client_id", app_id.as_str()),
                    ("code_challenge", challenge.as_str()),
                    ("code_challenge_method", "sha256"),
                ],
            )
            .await?;
        let device = parse_device_code(&response, verifier)?;
        let qr_data_url = render_qr_data_url(&device.qrcode)?;
        let (cancel, canceled) = watch::channel(false);
        let login_id = {
            let mut state = self.lock_state();
            if state.generation != generation || self.app_id() != app_id {
                return Err(CoreError::AUTH_CANCELLED);
            }
            Self::cancel_pending(&mut state);
            let login_id = state.next_login_id;
            state.next_login_id = login_id.saturating_add(1);
            state.pending = Some(PendingLogin {
                id: login_id,
                generation,
                app_id,
                device,
                cancel,
                canceled,
                deadline: Instant::now() + LOGIN_TTL,
            });
            login_id
        };
        Ok(LoginChallenge {
            login_id,
            qr_data_url,
        })
    }

    pub async fn poll_login(&self, login_id: u64) -> Result<LoginStatus, CoreError> {
        let pending = self.pending(login_id)?;
        if Instant::now() >= pending.deadline {
            self.clear_pending(login_id);
            return Err(CoreError::AUTH_EXPIRED);
        }
        if *pending.canceled.borrow() {
            return Err(CoreError::AUTH_CANCELLED);
        }
        let query = vec![
            ("uid", pending.device.uid.clone()),
            ("time", pending.device.time.to_string()),
            ("sign", pending.device.sign.clone()),
        ];
        let status = tokio::select! {
            _ = cancellation(pending.canceled.clone()) => return Err(CoreError::AUTH_CANCELLED),
            _ = tokio::time::sleep_until(pending.deadline.into()) => {
                self.clear_pending(login_id);
                return Err(CoreError::AUTH_EXPIRED);
            }
            response = self.http.get(QRCODE_STATUS_URL, &query, STATUS_TIMEOUT) => parse_device_status(&response?)?,
        };
        if !self.is_active(login_id) {
            return Err(CoreError::AUTH_CANCELLED);
        }
        match status {
            DeviceStatus::Waiting => Ok(LoginStatus::Waiting),
            DeviceStatus::Scanned => Ok(LoginStatus::Scanned),
            DeviceStatus::Canceled => {
                self.clear_pending(login_id);
                Err(CoreError::AUTH_CANCELLED)
            }
            DeviceStatus::Expired => {
                self.clear_pending(login_id);
                Err(CoreError::AUTH_EXPIRED)
            }
            DeviceStatus::Confirmed => self.exchange_login(login_id).await,
        }
    }

    pub fn cancel_login(&self, login_id: u64) {
        self.clear_pending(login_id);
    }

    pub fn logout(&self) -> Result<AuthStatus, CoreError> {
        self.ensure_restored()?;
        let mut state = self.lock_state();
        let id = self.selected(&state).map(|a| a.id.clone());
        if let Some(id) = id {
            self.invalidate_account(&mut state, &id)?;
        }
        Self::cancel_pending(&mut state);
        state.generation = state.generation.saturating_add(1);
        Ok(AuthStatus {
            authenticated: false,
            active_account_id: None,
        })
    }

    fn invalidate_account(&self, state: &mut AuthState, id: &str) -> Result<(), CoreError> {
        let mut vault = state.vault.clone();
        if let Some(account) = vault.accounts.iter_mut().find(|a| a.id == id) {
            account.session = None;
        }
        if vault.active_account_id.as_deref() == Some(id) {
            vault.active_account_id = None;
        }
        self.commit(state, vault)?;
        state.last_refresh_at.remove(id);
        Ok(())
    }

    pub fn invalidate_token(&self, token: &str) -> Result<(), CoreError> {
        let mut state = self.lock_state();
        let id = state
            .vault
            .accounts
            .iter()
            .find(|a| a.session.as_ref().is_some_and(|s| s.access_token == token))
            .map(|a| a.id.clone());
        if let Some(id) = id {
            self.invalidate_account(&mut state, &id)?;
        }
        Ok(())
    }

    pub async fn access_token(&self) -> Result<String, CoreError> {
        self.ensure_restored()?;
        let (account_id, session) = {
            let state = self.lock_state();
            let account = self.selected(&state).ok_or(CoreError::AUTH_REQUIRED)?;
            (
                account.id.clone(),
                account.session.clone().ok_or(CoreError::AUTH_REQUIRED)?,
            )
        };
        if !session.needs_refresh() {
            return Ok(session.access_token);
        }
        let _refresh_guard = self.refresh_lock.lock().await;
        let session = {
            let state = self.lock_state();
            // 传输用固定 scope；前台调用则不能在等待 refresh 时跳到另一个账号。
            let account = self
                .selected(&state)
                .filter(|a| a.id == account_id)
                .ok_or(CoreError::AUTH_REQUIRED)?;
            account.session.clone().ok_or(CoreError::AUTH_REQUIRED)?
        };
        if !session.needs_refresh()
            || self
                .lock_state()
                .last_refresh_at
                .get(&account_id)
                .is_some_and(|at| at.elapsed() < REFRESH_THROTTLE)
        {
            return Ok(session.access_token);
        }
        let fields = [("refresh_token", session.refresh_token.as_str())];
        let response = match self.http.post_form(REFRESH_TOKEN_URL, &fields).await {
            Err(CoreError::RATE_LIMITED) => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                self.http.post_form(REFRESH_TOKEN_URL, &fields).await
            }
            response => response,
        };
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                if error == CoreError::AUTH_EXPIRED {
                    self.invalidate_token(&session.access_token)?;
                }
                return Err(error);
            }
        };
        let token = match parse_token_pair(&response) {
            Ok(token) => token,
            Err(error) => {
                if error == CoreError::AUTH_EXPIRED {
                    self.invalidate_token(&session.access_token)?;
                }
                return Err(error);
            }
        };
        let refreshed = Session {
            app_id: session.app_id.clone(),
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: expires_at(token.expires_in),
        };
        if !self.persist_refreshed_session(
            &account_id,
            &session.refresh_token,
            refreshed.clone(),
        )? {
            return Err(CoreError::AUTH_REQUIRED);
        }
        self.lock_state()
            .last_refresh_at
            .insert(account_id, Instant::now());
        Ok(refreshed.access_token)
    }

    async fn exchange_login(&self, login_id: u64) -> Result<LoginStatus, CoreError> {
        let pending = self.pending(login_id)?;
        let response = self
            .http
            .post_form(
                DEVICE_TOKEN_URL,
                &[
                    ("uid", pending.device.uid.as_str()),
                    ("code_verifier", pending.device.verifier.as_str()),
                ],
            )
            .await?;
        let token = parse_token_pair(&response)?;
        let info = get_user_info(&self.http, &token.access_token).await?;
        let session = Session {
            app_id: pending.app_id,
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: expires_at(token.expires_in),
        };
        if !self.persist_login_session(login_id, session, &info)? {
            return Err(CoreError::AUTH_CANCELLED);
        }
        Ok(LoginStatus::Authenticated)
    }

    fn persist_login_session(
        &self,
        login_id: u64,
        session: Session,
        info: &UserInfo,
    ) -> Result<bool, CoreError> {
        let mut state = self.lock_state();
        let Some(pending) = state.pending.as_ref() else {
            return Ok(false);
        };
        if pending.id != login_id
            || pending.generation != state.generation
            || pending.app_id != session.app_id
            || self.app_id() != session.app_id
            || *pending.canceled.borrow()
            || Instant::now() >= pending.deadline
        {
            return Ok(false);
        }
        let mut vault = state.vault.clone();
        let id = if let Some(account) = vault.accounts.iter_mut().find(|a| {
            a.app_id == session.app_id && a.user_id.as_deref() == Some(info.user_id.as_str())
        }) {
            account.session = Some(session);
            account.user_name = info.user_name.clone();
            account.id.clone()
        } else {
            let id = Uuid::new_v4().to_string();
            vault.accounts.push(SavedAccount {
                id: id.clone(),
                app_id: session.app_id.clone(),
                user_id: Some(info.user_id.clone()),
                user_name: info.user_name.clone(),
                session: Some(session),
                legacy_data: false,
            });
            id
        };
        vault.active_account_id = Some(id.clone());
        self.commit(&mut state, vault)?;
        state.pending = None;
        state.generation = state.generation.saturating_add(1);
        state.last_refresh_at.remove(&id);
        Ok(true)
    }

    fn persist_refreshed_session(
        &self,
        id: &str,
        expected_refresh_token: &str,
        session: Session,
    ) -> Result<bool, CoreError> {
        let mut state = self.lock_state();
        let mut vault = state.vault.clone();
        let Some(account) = vault.accounts.iter_mut().find(|a| a.id == id) else {
            return Ok(false);
        };
        if account.app_id != session.app_id
            || account
                .session
                .as_ref()
                .is_none_or(|s| s.refresh_token != expected_refresh_token)
        {
            return Ok(false);
        }
        account.session = Some(session);
        self.commit(&mut state, vault)?;
        Ok(true)
    }

    pub fn remember_user_info(&self, token: &str, info: &UserInfo) -> Result<(), CoreError> {
        let mut state = self.lock_state();
        let mut vault = state.vault.clone();
        let Some(account) = vault
            .accounts
            .iter_mut()
            .find(|a| a.session.as_ref().is_some_and(|s| s.access_token == token))
        else {
            return Ok(());
        };
        if account
            .user_id
            .as_ref()
            .is_some_and(|id| id != &info.user_id)
        {
            return Err(CoreError::INVALID_RESPONSE);
        }
        if account.user_id.as_ref() == Some(&info.user_id) && account.user_name == info.user_name {
            return Ok(());
        }
        account.user_id = Some(info.user_id.clone());
        account.user_name = info.user_name.clone();
        self.commit(&mut state, vault)
    }

    fn cancel_pending(state: &mut AuthState) {
        if let Some(pending) = state.pending.take() {
            pending.cancel.send_replace(true);
        }
    }
    fn pending(&self, login_id: u64) -> Result<PendingLogin, CoreError> {
        self.lock_state()
            .pending
            .clone()
            .filter(|p| p.id == login_id)
            .ok_or(CoreError::AUTH_CANCELLED)
    }
    fn is_active(&self, login_id: u64) -> bool {
        let state = self.lock_state();
        state.pending.as_ref().is_some_and(|p| {
            p.id == login_id && p.generation == state.generation && !*p.canceled.borrow()
        })
    }
    fn clear_pending(&self, login_id: u64) {
        let mut state = self.lock_state();
        if state.pending.as_ref().is_some_and(|p| p.id == login_id) {
            Self::cancel_pending(&mut state);
        }
    }
    fn app_id(&self) -> String {
        self.app_id.as_ref().clone()
    }
    fn lock_state(&self) -> std::sync::MutexGuard<'_, AuthState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn decode_vault(raw: &str) -> Result<AccountVault, CoreError> {
    let vault = if let Ok(vault) = serde_json::from_str::<AccountVault>(raw) {
        vault
    } else {
        let session: Session = serde_json::from_str(raw).map_err(|_| CoreError::KEYCHAIN)?;
        let id = Uuid::new_v4().to_string();
        AccountVault {
            active_account_id: Some(id.clone()),
            accounts: vec![SavedAccount {
                id,
                app_id: session.app_id.clone(),
                user_id: None,
                user_name: None,
                session: Some(session),
                legacy_data: true,
            }],
            ..AccountVault::default()
        }
    };
    let mut ids = std::collections::HashSet::new();
    if vault.version != 2
        || vault.accounts.iter().any(|a| {
            Uuid::parse_str(&a.id).is_err()
                || !ids.insert(a.id.as_str())
                || a.app_id.is_empty()
                || a.session.as_ref().is_some_and(|s| {
                    s.app_id != a.app_id
                        || s.access_token.is_empty()
                        || s.refresh_token.is_empty()
                        || s.access_token.len() > MAX_TOKEN_LENGTH
                        || s.refresh_token.len() > MAX_TOKEN_LENGTH
                })
        })
        || vault
            .active_account_id
            .as_ref()
            .is_some_and(|id| !ids.contains(id.as_str()))
    {
        return Err(CoreError::KEYCHAIN);
    }
    Ok(vault)
}

async fn cancellation(mut canceled: watch::Receiver<bool>) {
    if *canceled.borrow() {
        return;
    }
    let _ = canceled.changed().await;
}

pub fn generate_code_verifier() -> String {
    let first = Uuid::new_v4().simple().to_string();
    let second = Uuid::new_v4().simple().to_string();
    format!("{first}{second}")
}

pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn render_qr_data_url(content: &str) -> Result<String, CoreError> {
    let code = QrCode::new(content.as_bytes()).map_err(|_| CoreError::INVALID_RESPONSE)?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(280, 280)
        .quiet_zone(true)
        .build();
    let encoded = STANDARD.encode(svg.as_bytes());
    Ok(format!("data:image/svg+xml;base64,{encoded}"))
}

fn parse_device_code(value: &Value, verifier: String) -> Result<DeviceCode, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let uid = json::string(object.get("uid").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let time = json::i64(object.get("time").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if time < 0 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let qrcode = json::string(object.get("qrcode").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if qrcode.len() > 4096 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let sign = json::string(object.get("sign").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    Ok(DeviceCode {
        uid,
        time,
        qrcode: qrcode.to_owned(),
        sign,
        verifier,
    })
}

fn parse_device_status(value: &Value) -> Result<DeviceStatus, CoreError> {
    let envelope = read_envelope(value)?;
    if !envelope.state {
        return Ok(DeviceStatus::Expired);
    }
    if envelope.code.is_some_and(|code| code != 0) {
        return Err(crate::http::error_for_code(envelope.code));
    }
    if envelope.data.is_null() {
        return Ok(DeviceStatus::Waiting);
    }
    let object = json::object(&envelope.data)?;
    // 未扫码的长轮询正常结束时，服务可返回空对象；非空数据必须携带状态。
    if object.is_empty() {
        return Ok(DeviceStatus::Waiting);
    }
    let status = json::i64(object.get("status").ok_or(CoreError::INVALID_RESPONSE)?)?;
    match status {
        0 => Ok(DeviceStatus::Waiting),
        1 => Ok(DeviceStatus::Scanned),
        2 => Ok(DeviceStatus::Confirmed),
        -1 => Ok(DeviceStatus::Expired),
        -2 => Ok(DeviceStatus::Canceled),
        _ => Err(CoreError::INVALID_RESPONSE),
    }
}

fn parse_token_pair(value: &Value) -> Result<TokenPair, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let access_token = object
        .get("access_token")
        .ok_or(CoreError::INVALID_RESPONSE)
        .and_then(json::string)?;
    let refresh_token = object
        .get("refresh_token")
        .ok_or(CoreError::INVALID_RESPONSE)
        .and_then(json::string)?;
    if access_token.len() > MAX_TOKEN_LENGTH || refresh_token.len() > MAX_TOKEN_LENGTH {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let expires_in = json::i64(
        object
            .get("expires_in")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?;
    if expires_in <= 0 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok(TokenPair {
        access_token: access_token.to_owned(),
        refresh_token: refresh_token.to_owned(),
        expires_in,
    })
}

fn expires_at(expires_in: i64) -> i64 {
    now_ms().saturating_add(expires_in.saturating_mul(1000))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn computes_rfc7636_challenge_vector() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn generated_verifier_has_pkce_shape() {
        let verifier = generate_code_verifier();
        assert_eq!(verifier.len(), 64);
        assert!(
            verifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.')
        );
    }

    #[test]
    fn parses_device_code_and_statuses() {
        let response = json!({
            "state": 1,
            "data": {
                "uid": "device-uid",
                "time": 1770000000,
                "qrcode": "https://qrcodeapi.115.com/qr/1",
                "sign": "sign"
            }
        });
        let device = parse_device_code(&response, "verifier".to_owned()).unwrap();
        assert_eq!(device.uid, "device-uid");
        assert_eq!(device.time, 1770000000);

        assert_eq!(
            parse_device_status(&json!({"state": 1})).unwrap(),
            DeviceStatus::Waiting
        );
        assert_eq!(
            parse_device_status(&json!({"state": 1, "data": {"status": 1}})).unwrap(),
            DeviceStatus::Scanned
        );
        assert_eq!(
            parse_device_status(&json!({"state": 1, "data": {"status": 2}})).unwrap(),
            DeviceStatus::Confirmed
        );
        assert_eq!(
            parse_device_status(&json!({"state": 1, "data": {"status": -1}})).unwrap(),
            DeviceStatus::Expired
        );
        assert_eq!(
            parse_device_status(&json!({"state": 1, "data": {"status": -2}})).unwrap(),
            DeviceStatus::Canceled
        );
        assert_eq!(
            parse_device_status(&json!({"state": 0})).unwrap(),
            DeviceStatus::Expired
        );
    }

    #[test]
    fn idle_poll_waits_but_malformed_events_and_service_errors_do_not() {
        assert_eq!(
            parse_device_status(&json!({"state": 1, "code": 0, "message": "", "data": {}})),
            Ok(DeviceStatus::Waiting)
        );
        for data in [json!({"msg": "event"}), json!({"status": 3}), json!([])] {
            assert_eq!(
                parse_device_status(&json!({"state": 1, "code": 0, "data": data})),
                Err(CoreError::INVALID_RESPONSE)
            );
        }
        assert_eq!(
            parse_device_status(&json!({"state": 1, "code": 406, "data": {}})),
            Err(CoreError::RATE_LIMITED)
        );
    }

    #[test]
    fn parses_token_pair_and_rejects_missing_fields() {
        let token = parse_token_pair(&json!({
            "state": true,
            "data": {
                "access_token": "access",
                "refresh_token": "refresh",
                "expires_in": 7200
            }
        }))
        .unwrap();
        assert_eq!(token.access_token, "access");
        assert_eq!(token.refresh_token, "refresh");
        assert_eq!(token.expires_in, 7200);

        assert!(matches!(
            parse_token_pair(&json!({"state": true, "data": {"access_token": "a"}})),
            Err(CoreError::INVALID_RESPONSE)
        ));
    }

    #[test]
    fn renders_qr_as_data_url_without_exposing_content() {
        let data_url = render_qr_data_url("https://qrcodeapi.115.com/qr/1").unwrap();
        assert!(data_url.starts_with("data:image/svg+xml;base64,"));
        assert!(!data_url.contains("qrcodeapi.115.com"));
    }

    #[test]
    fn refresh_margin_marks_expired_sessions() {
        let active = Session {
            app_id: "app".to_owned(),
            access_token: "access".to_owned(),
            refresh_token: "refresh".to_owned(),
            expires_at: i64::MAX,
        };
        let expired = Session {
            expires_at: 0,
            ..active.clone()
        };
        assert!(!active.needs_refresh());
        assert!(expired.needs_refresh());
    }

    fn session(user: &str) -> Session {
        Session {
            app_id: "app".into(),
            access_token: format!("access-{user}"),
            refresh_token: format!("refresh-{user}"),
            expires_at: i64::MAX,
        }
    }
    fn info(user: &str) -> UserInfo {
        UserInfo {
            user_id: user.into(),
            user_name: Some(format!("User {user}")),
            space_used: None,
            space_total: None,
            vip_level_name: None,
        }
    }
    fn pending(manager: &AuthManager, id: u64) -> watch::Receiver<bool> {
        let (cancel, canceled) = watch::channel(false);
        let mut state = manager.lock_state();
        state.pending = Some(PendingLogin {
            id,
            generation: state.generation,
            app_id: "app".into(),
            device: DeviceCode {
                uid: "uid".into(),
                time: 1,
                qrcode: "qr".into(),
                sign: "sign".into(),
                verifier: "v".into(),
            },
            cancel,
            canceled: canceled.clone(),
            deadline: Instant::now() + LOGIN_TTL,
        });
        canceled
    }
    fn login(manager: &AuthManager, user: &str) -> String {
        manager.ensure_restored().unwrap();
        pending(manager, 7);
        assert!(
            manager
                .persist_login_session(7, session(user), &info(user))
                .unwrap()
        );
        manager.account_context().unwrap().id
    }
    fn manager(store: Arc<MemorySessionStore>) -> AuthManager {
        AuthManager::with_store(HttpClient::new().unwrap(), "app".into(), store)
    }

    #[tokio::test]
    async fn cancelling_added_login_keeps_current_account_and_wakes_waiter() {
        let manager = manager(Arc::default());
        let id = login(&manager, "1");
        let canceled = pending(&manager, 8);
        let waiter = tokio::spawn(cancellation(canceled.clone()));
        manager.cancel_login(8);
        waiter.await.unwrap();
        assert!(*canceled.borrow());
        assert_eq!(manager.status().unwrap().active_account_id, Some(id));
        assert!(
            !manager
                .persist_login_session(8, session("2"), &info("2"))
                .unwrap()
        );
    }

    #[test]
    fn legacy_session_migrates_in_same_store_and_keeps_legacy_task_scope() {
        let store = Arc::new(MemorySessionStore::default());
        *store.raw.lock().unwrap() = Some(serde_json::to_string(&session("1")).unwrap());
        let manager = manager(store.clone());
        let context = manager.account_context().unwrap();
        assert!(context.legacy_data);
        assert!(manager.for_account(context.clone()).task_scope().is_none());
        manager.remember_user_info("access-1", &info("1")).unwrap();
        assert_eq!(login(&manager, "1"), context.id);
        assert_eq!(manager.accounts().unwrap().len(), 1);
        let restored =
            super::AuthManager::with_store(HttpClient::new().unwrap(), "app".into(), store);
        assert_eq!(restored.account_context().unwrap().id, context.id);
    }

    #[tokio::test]
    async fn saves_switches_restores_and_reauthenticates_without_duplicates() {
        let store = Arc::new(MemorySessionStore::default());
        let manager = manager(store.clone());
        let first = login(&manager, "1");
        let bound = manager.for_account(manager.account_context().unwrap());
        let second = login(&manager, "2");
        assert_ne!(first, second);
        assert_eq!(bound.access_token().await.unwrap(), "access-1");
        assert_eq!(manager.access_token().await.unwrap(), "access-2");
        assert_eq!(manager.accounts().unwrap().len(), 2);
        manager.switch_account(&first).await.unwrap();
        assert_eq!(manager.access_token().await.unwrap(), "access-1");
        assert_eq!(login(&manager, "2"), second);
        manager.logout().unwrap();
        assert_eq!(
            manager
                .accounts()
                .unwrap()
                .iter()
                .filter(|a| a.needs_login)
                .count(),
            1
        );
        manager.switch_account(&first).await.unwrap();
        let restored =
            super::AuthManager::with_store(HttpClient::new().unwrap(), "app".into(), store);
        assert_eq!(restored.status().unwrap().active_account_id, Some(first));
    }

    #[tokio::test]
    async fn keychain_save_failure_rolls_back_login_switch_and_logout() {
        use std::sync::atomic::Ordering;
        let store = Arc::new(MemorySessionStore::default());
        let manager = manager(store.clone());
        let first = login(&manager, "1");
        let second = login(&manager, "2");
        let before = store.load().unwrap();
        store.fail_save.store(true, Ordering::SeqCst);
        assert_eq!(
            manager.switch_account(&first).await,
            Err(CoreError::KEYCHAIN)
        );
        assert!(matches!(manager.logout(), Err(CoreError::KEYCHAIN)));
        pending(&manager, 9);
        assert_eq!(
            manager.persist_login_session(9, session("3"), &info("3")),
            Err(CoreError::KEYCHAIN)
        );
        assert_eq!(manager.status().unwrap().active_account_id, Some(second));
        assert_eq!(manager.accounts().unwrap().len(), 2);
        assert_eq!(store.load().unwrap(), before);
    }

    #[tokio::test]
    async fn stale_expiry_refresh_and_login_do_not_replace_current_account() {
        let manager = manager(Arc::default());
        let first = login(&manager, "1");
        let second = login(&manager, "2");
        let canceled = pending(&manager, 9);
        manager.switch_account(&first).await.unwrap();
        assert!(*canceled.borrow());
        assert!(
            !manager
                .persist_login_session(9, session("3"), &info("3"))
                .unwrap()
        );
        assert!(
            !manager
                .persist_refreshed_session(&first, "stale-refresh", session("1"))
                .unwrap()
        );
        manager.invalidate_token("access-2").unwrap();
        assert_eq!(manager.status().unwrap().active_account_id, Some(first));
        assert_eq!(
            manager.switch_account(&second).await,
            Err(CoreError::AUTH_REQUIRED)
        );
    }

    #[tokio::test]
    async fn refresh_throttle_is_scoped_and_refresh_keeps_selection() {
        let manager = manager(Arc::default());
        let first = login(&manager, "1");
        let bound = manager.for_account(manager.account_context().unwrap());
        let second = login(&manager, "2");
        let replacement = Session {
            expires_at: 0,
            ..session("1")
        };
        assert!(
            manager
                .persist_refreshed_session(&first, "refresh-1", replacement)
                .unwrap()
        );
        manager
            .lock_state()
            .last_refresh_at
            .insert(first.clone(), Instant::now());
        assert_eq!(bound.access_token().await.unwrap(), "access-1");
        assert_eq!(
            manager.status().unwrap().active_account_id,
            Some(second.clone())
        );
        assert!(!manager.lock_state().last_refresh_at.contains_key(&second));
        assert!(
            manager
                .persist_refreshed_session(&first, "refresh-1", session("1"))
                .unwrap()
        );
        assert_eq!(manager.status().unwrap().active_account_id, Some(second));
    }

    #[tokio::test]
    async fn app_id_isolates_accounts_and_malformed_store_is_preserved() {
        let store = Arc::new(MemorySessionStore::default());
        let manager = manager(store.clone());
        let id = login(&manager, "1");
        let manager = AuthManager::with_store(
            HttpClient::new().unwrap(),
            "another-app".into(),
            store.clone(),
        );
        assert!(!manager.status().unwrap().authenticated);
        assert!(manager.accounts().unwrap().is_empty());
        assert_eq!(
            manager.switch_account(&id).await,
            Err(CoreError::ACCOUNT_UNKNOWN)
        );
        *store.raw.lock().unwrap() = Some("invalid".into());
        let restored =
            super::AuthManager::with_store(HttpClient::new().unwrap(), "app".into(), store.clone());
        assert!(matches!(restored.status(), Err(CoreError::KEYCHAIN)));
        assert_eq!(store.load().unwrap().as_deref(), Some("invalid"));
    }
    #[test]
    fn stale_token_expiry_cannot_invalidate_refreshed_session_or_leak_credentials() {
        let manager = manager(Arc::default());
        let id = login(&manager, "1");
        let refreshed = Session {
            access_token: "rotated-access".into(),
            refresh_token: "rotated-refresh".into(),
            ..session("1")
        };
        assert!(
            manager
                .persist_refreshed_session(&id, "refresh-1", refreshed)
                .unwrap()
        );
        manager.invalidate_token("access-1").unwrap();
        assert!(manager.status().unwrap().authenticated);
        let dto = serde_json::to_value(manager.accounts().unwrap()).unwrap();
        let object = dto[0].as_object().unwrap();
        assert_eq!(object.len(), 5);
        for forbidden in ["accessToken", "refreshToken", "session", "appId"] {
            assert!(!object.contains_key(forbidden));
        }
        assert!(
            !manager
                .persist_refreshed_session(&id, "refresh-1", session("1"))
                .unwrap()
        );
    }

    #[test]
    fn migration_save_failure_does_not_activate_or_overwrite_legacy_session() {
        let store = Arc::new(MemorySessionStore::default());
        let raw = serde_json::to_string(&session("1")).unwrap();
        *store.raw.lock().unwrap() = Some(raw.clone());
        store
            .fail_save
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let manager = manager(store.clone());
        assert!(matches!(manager.status(), Err(CoreError::KEYCHAIN)));
        assert!(!manager.lock_state().restored);
        assert!(manager.lock_state().vault.accounts.is_empty());
        assert_eq!(store.load().unwrap(), Some(raw));
    }
}

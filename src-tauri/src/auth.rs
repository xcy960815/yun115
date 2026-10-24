use std::sync::{Mutex, RwLock};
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

const LOGIN_TTL: Duration = Duration::from_secs(5 * 60);
const REFRESH_MARGIN_MS: i64 = 60_000;
/// 刷新成功后的节流窗口：窗口内即使仍满足提前量也不再发起 refreshToken
///（115-Desktop 同款 10 秒节流，见 docs/archive/analysis/auth.md；防御服务端返回极短
/// expires_in 导致的连续刷新）。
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
    app_id: String,
    device: DeviceCode,
    cancel: watch::Sender<bool>,
    canceled: watch::Receiver<bool>,
    deadline: Instant,
}

struct AuthState {
    session: Option<Session>,
    pending: Option<PendingLogin>,
    next_login_id: u64,
    /// 最近一次刷新成功的时间；节流窗口内跳过再次刷新。
    last_refresh_at: Option<Instant>,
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
}

pub struct AuthManager {
    http: HttpClient,
    app_id: RwLock<String>,
    state: Mutex<AuthState>,
    refresh_lock: AsyncMutex<()>,
}

impl AuthManager {
    pub fn new(http: HttpClient, app_id: String) -> Self {
        Self {
            http,
            app_id: RwLock::new(app_id),
            state: Mutex::new(AuthState {
                session: None,
                pending: None,
                next_login_id: 1,
                last_refresh_at: None,
            }),
            refresh_lock: AsyncMutex::new(()),
        }
    }

    pub fn set_app_id(&self, app_id: String) {
        let mut state = self.lock_state();
        if let Some(pending) = state.pending.take() {
            let _ = pending.cancel.send(true);
        }
        drop(state);
        *self
            .app_id
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = app_id;
    }

    pub fn ensure_restored(&self) -> Result<bool, CoreError> {
        let app_id = self.app_id();
        if app_id.is_empty() {
            return Ok(false);
        }
        if self.lock_state().session.is_some() {
            return Ok(true);
        }

        let raw = keychain::load_auth_session().map_err(|_| CoreError::KEYCHAIN)?;
        let Some(raw) = raw else {
            return Ok(false);
        };
        let session: Session = match serde_json::from_str(&raw) {
            Ok(session) => session,
            Err(_) => {
                keychain::delete_auth_session().map_err(|_| CoreError::KEYCHAIN)?;
                return Ok(false);
            }
        };

        if session.app_id != app_id {
            keychain::delete_auth_session().map_err(|_| CoreError::KEYCHAIN)?;
            return Ok(false);
        }

        let mut state = self.lock_state();
        if state.session.is_none() {
            state.session = Some(session);
        }
        Ok(true)
    }

    pub fn has_credentials(&self) -> Result<bool, CoreError> {
        if self.lock_state().session.is_some() {
            return Ok(true);
        }
        let app_id = self.app_id();
        if app_id.is_empty() {
            return Ok(false);
        }
        let raw = keychain::load_auth_session().map_err(|_| CoreError::KEYCHAIN)?;
        let Some(raw) = raw else {
            return Ok(false);
        };
        let session: Session = match serde_json::from_str(&raw) {
            Ok(session) => session,
            Err(_) => {
                keychain::delete_auth_session().map_err(|_| CoreError::KEYCHAIN)?;
                return Ok(false);
            }
        };
        Ok(session.app_id == app_id)
    }

    pub fn status(&self) -> Result<AuthStatus, CoreError> {
        Ok(AuthStatus {
            authenticated: self.ensure_restored()?,
        })
    }

    pub async fn start_login(&self) -> Result<LoginChallenge, CoreError> {
        if self.ensure_restored()? {
            return Err(CoreError::LOGOUT_REQUIRED);
        }
        let app_id = self.app_id();
        if app_id.is_empty() {
            return Err(CoreError::INVALID_APP_ID);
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
            if let Some(previous) = state.pending.take() {
                let _ = previous.cancel.send(true);
            }
            let login_id = state.next_login_id;
            state.next_login_id = login_id.saturating_add(1);
            state.pending = Some(PendingLogin {
                id: login_id,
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
            response = self.http.get(QRCODE_STATUS_URL, &query, STATUS_TIMEOUT) => {
                parse_device_status(&response?)?
            }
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
        self.clear_session()?;
        Ok(AuthStatus {
            authenticated: false,
        })
    }

    pub fn invalidate(&self) -> Result<(), CoreError> {
        self.clear_session()
    }

    pub async fn access_token(&self) -> Result<String, CoreError> {
        if !self.ensure_restored()? {
            return Err(CoreError::AUTH_REQUIRED);
        }
        let session = self
            .lock_state()
            .session
            .clone()
            .ok_or(CoreError::AUTH_REQUIRED)?;
        if !session.needs_refresh() {
            return Ok(session.access_token);
        }

        let _refresh_guard = self.refresh_lock.lock().await;
        let session = self
            .lock_state()
            .session
            .clone()
            .ok_or(CoreError::AUTH_REQUIRED)?;
        if !session.needs_refresh() {
            return Ok(session.access_token);
        }
        if self
            .lock_state()
            .last_refresh_at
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
                    self.invalidate()?;
                }
                return Err(error);
            }
        };
        let token = parse_token_pair(&response)?;
        let refreshed = Session {
            app_id: session.app_id.clone(),
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: expires_at(token.expires_in),
        };
        if !self.persist_refreshed_session(&session.refresh_token, refreshed.clone())? {
            return Err(CoreError::AUTH_REQUIRED);
        }
        self.lock_state().last_refresh_at = Some(Instant::now());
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
        let session = Session {
            app_id: pending.app_id.clone(),
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: expires_at(token.expires_in),
        };
        if !self.persist_login_session(login_id, session)? {
            return Err(CoreError::AUTH_CANCELLED);
        }
        Ok(LoginStatus::Authenticated)
    }

    fn persist_login_session(&self, login_id: u64, session: Session) -> Result<bool, CoreError> {
        let mut state = self.lock_state();
        let Some(pending) = state.pending.as_ref() else {
            return Ok(false);
        };
        if pending.id != login_id || *pending.canceled.borrow() {
            return Ok(false);
        }
        let raw = match serde_json::to_string(&session) {
            Ok(raw) => raw,
            Err(_) => {
                state.pending = None;
                return Err(CoreError::KEYCHAIN);
            }
        };
        if keychain::save_auth_session(&raw).is_err() {
            state.pending = None;
            return Err(CoreError::KEYCHAIN);
        }
        state.session = Some(session);
        state.pending = None;
        Ok(true)
    }

    fn persist_refreshed_session(
        &self,
        expected_refresh_token: &str,
        session: Session,
    ) -> Result<bool, CoreError> {
        let mut state = self.lock_state();
        let Some(current) = state.session.as_ref() else {
            return Ok(false);
        };
        if current.refresh_token != expected_refresh_token {
            return Ok(false);
        }
        let raw = serde_json::to_string(&session).map_err(|_| CoreError::KEYCHAIN)?;
        keychain::save_auth_session(&raw).map_err(|_| CoreError::KEYCHAIN)?;
        state.session = Some(session);
        Ok(true)
    }

    fn clear_session(&self) -> Result<(), CoreError> {
        let mut state = self.lock_state();
        if let Some(pending) = state.pending.take() {
            let _ = pending.cancel.send(true);
        }
        state.session = None;
        drop(state);
        keychain::delete_auth_session().map_err(|_| CoreError::KEYCHAIN)
    }

    fn pending(&self, login_id: u64) -> Result<PendingLogin, CoreError> {
        self.lock_state()
            .pending
            .clone()
            .filter(|pending| pending.id == login_id)
            .ok_or(CoreError::AUTH_CANCELLED)
    }

    fn is_active(&self, login_id: u64) -> bool {
        self.lock_state()
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == login_id && !*pending.canceled.borrow())
    }

    fn clear_pending(&self, login_id: u64) {
        let mut state = self.lock_state();
        let should_clear = state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == login_id);
        if should_clear && let Some(pending) = state.pending.take() {
            let _ = pending.cancel.send(true);
        }
    }

    fn app_id(&self) -> String {
        self.app_id
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, AuthState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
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
    if envelope.data.is_null() {
        return Ok(DeviceStatus::Waiting);
    }
    let object = json::object(&envelope.data)?;
    let status = json::i64(object.get("status").ok_or(CoreError::INVALID_RESPONSE)?)?;
    match status {
        0 => Ok(DeviceStatus::Waiting),
        1 => Ok(DeviceStatus::Scanned),
        2 => Ok(DeviceStatus::Confirmed),
        -1 | -2 => Ok(DeviceStatus::Canceled),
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
            DeviceStatus::Canceled
        );
        assert_eq!(
            parse_device_status(&json!({"state": 0})).unwrap(),
            DeviceStatus::Expired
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

    #[tokio::test]
    async fn cancelling_login_wakes_waiter_and_clears_pending() {
        let manager = AuthManager::new(HttpClient::new().unwrap(), "app".to_owned());
        let (cancel, canceled) = watch::channel(false);
        {
            let mut state = manager.lock_state();
            state.pending = Some(PendingLogin {
                id: 7,
                app_id: "app".to_owned(),
                device: DeviceCode {
                    uid: "uid".to_owned(),
                    time: 1,
                    qrcode: "qr".to_owned(),
                    sign: "sign".to_owned(),
                    verifier: "verifier".to_owned(),
                },
                cancel,
                canceled: canceled.clone(),
                deadline: Instant::now() + LOGIN_TTL,
            });
        }
        let waiter = tokio::spawn(cancellation(canceled.clone()));
        manager.cancel_login(7);
        waiter.await.unwrap();
        assert!(*canceled.borrow());
        assert!(manager.lock_state().pending.is_none());
    }

    #[test]
    fn refresh_persist_rejects_a_replaced_session() {
        let manager = AuthManager::new(HttpClient::new().unwrap(), "app".to_owned());
        let current = Session {
            app_id: "app".to_owned(),
            access_token: "access".to_owned(),
            refresh_token: "refresh".to_owned(),
            expires_at: i64::MAX,
        };
        let replacement = Session {
            access_token: "new-access".to_owned(),
            refresh_token: "new-refresh".to_owned(),
            ..current.clone()
        };
        {
            let mut state = manager.lock_state();
            state.session = Some(current);
        }
        assert!(
            !manager
                .persist_refreshed_session("different-refresh", replacement)
                .unwrap()
        );
    }

    #[tokio::test]
    async fn refresh_throttle_returns_current_token_within_window() {
        let manager = AuthManager::new(HttpClient::new().unwrap(), "app".to_owned());
        {
            let mut state = manager.lock_state();
            state.session = Some(Session {
                app_id: "app".to_owned(),
                access_token: "access".to_owned(),
                refresh_token: "refresh".to_owned(),
                // 已满足提前量，但节流窗口内的调用不得发起网络刷新。
                expires_at: 0,
            });
            state.last_refresh_at = Some(Instant::now());
        }
        let token = manager.access_token().await.unwrap();
        assert_eq!(token, "access");
        // 窗口外（模拟刚过 10 秒）恢复刷新路径：此处断言会走网络并失败，
        // 证明节流确实拦截了刷新。
        {
            let mut state = manager.lock_state();
            state.last_refresh_at =
                Some(Instant::now() - REFRESH_THROTTLE - Duration::from_secs(1));
        }
        assert!(manager.access_token().await.is_err());
    }
}

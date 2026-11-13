use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::auth::{AccountView, AuthManager, LoginChallenge, LoginStatus};
use crate::download::DownloadLimits;
use crate::error::CoreError;
use crate::files::{
    BatchMutationResult, CloudPage, CreatedFolder, DownloadSpeedInfo, FileDetail, FilesQuery,
    RecyclePage, RecycleQuery, RestoreAllRecycleResult, SearchQuery, UpdatedFile, copy_files,
    create_folder, delete_files, empty_recycle, get_file_detail, list_files, list_recycle,
    move_files, purge_recycle, rename_file, restore_all_recycle, restore_recycle, search_files,
    set_star,
};
use crate::http::HttpClient;
use crate::offline::{
    AddOfflineBtRequest, AddOfflineBtResult, AddOfflineTorrentLocalOutcome,
    AddOfflineTorrentLocalRequest, AddOfflineUrlsRequest, AddOfflineUrlsResult,
    ConfirmOfflineTorrentLocalRequest, DeleteOfflineTaskRequest, OfflineClearFlag,
    OfflineListQuery, OfflineQuota, OfflineTaskPage, PreviewOfflineBtRequest,
    PreviewOfflineTorrentLocalRequest, PreviewOfflineTorrentLocalResult, TorrentPreview,
    add_offline_bt, add_offline_bt_with_pick, add_offline_urls, clear_offline_tasks,
    delete_offline_task, get_offline_quota, list_offline_tasks, preview_offline_bt,
    preview_offline_bt_with_pick,
};
use crate::storage::{OPEN_API_APP_ID, Settings, SettingsStore, validate_download_limits};
use crate::upload::stage_local_file;
use crate::user::{UserInfo, get_user_info};
use uuid::Uuid;

struct SettingsState {
    value: Settings,
    error: Option<CoreError>,
}

/// 本地种子预览后暂存的 BT 凭证；仅存于内存，不进入 IPC。
struct PendingLocalTorrent {
    account_id: String,
    pick_code: String,
    sha1_hex: String,
    wp_path_id: String,
    local_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub authenticated: bool,
    pub active_account_id: Option<String>,
    pub download_concurrency: u8,
    pub download_rate_limit_kib: u32,
    pub close_to_tray: bool,
}

pub struct AppCore {
    settings_store: SettingsStore,
    settings: Mutex<SettingsState>,
    http: HttpClient,
    auth: Arc<AuthManager>,
    download_limits: DownloadLimits,
    pending_local_torrent: Mutex<Option<(String, PendingLocalTorrent)>>,
    /// 本地视频代理，首次播放时懒启动。
    video_proxy: tokio::sync::OnceCell<Arc<crate::video_proxy::VideoProxy>>,
}

impl AppCore {
    pub fn new(data_directory: PathBuf) -> Result<Self, CoreError> {
        let settings_store = SettingsStore::new(data_directory);
        let (value, error) = match settings_store.load() {
            Ok(value) => (value, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let http = HttpClient::new()?;
        let auth = Arc::new(AuthManager::new(http.clone(), OPEN_API_APP_ID.to_owned()));
        let download_limits =
            DownloadLimits::new(value.download_concurrency, value.download_rate_limit_kib);
        Ok(Self {
            settings_store,
            settings: Mutex::new(SettingsState { value, error }),
            http,
            auth,
            download_limits,
            pending_local_torrent: Mutex::new(None),
            video_proxy: tokio::sync::OnceCell::new(),
        })
    }

    /// 下载进程异步运行所需的引用；不属于本 crate 的 DownloadManager 用它取 token。
    pub fn auth(&self) -> &Arc<AuthManager> {
        &self.auth
    }

    pub fn http_client(&self) -> HttpClient {
        self.http.clone()
    }

    /// 下载管理器与设置保存共享同一句柄，修改后立即作用于排队与限速。
    pub fn download_limits(&self) -> DownloadLimits {
        self.download_limits.clone()
    }

    pub fn snapshot(&self) -> Result<AppSnapshot, CoreError> {
        self.ensure_settings()?;
        let settings = self.settings_lock();
        let download_concurrency = settings.value.download_concurrency;
        let download_rate_limit_kib = settings.value.download_rate_limit_kib;
        let close_to_tray = settings.value.close_to_tray;
        drop(settings);
        let auth = self.auth.status()?;
        Ok(AppSnapshot {
            authenticated: auth.authenticated,
            active_account_id: auth.active_account_id,
            download_concurrency,
            download_rate_limit_kib,
            close_to_tray,
        })
    }

    pub fn close_to_tray(&self) -> Result<bool, CoreError> {
        self.ensure_settings()?;
        Ok(self.settings_lock().value.close_to_tray)
    }

    pub fn set_close_to_tray(&self, close_to_tray: bool) -> Result<AppSnapshot, CoreError> {
        self.ensure_settings()?;
        let mut settings = self.settings_lock().value.clone();
        settings.close_to_tray = close_to_tray;
        self.settings_store.save(&settings)?;
        {
            let mut state = self.settings_lock();
            state.value = settings;
            state.error = None;
        }
        self.snapshot()
    }

    pub fn save_download_settings(
        &self,
        concurrency: u8,
        rate_limit_kib: u32,
        close_to_tray: bool,
    ) -> Result<AppSnapshot, CoreError> {
        self.ensure_settings()?;
        validate_download_limits(concurrency, rate_limit_kib)?;

        let mut settings = self.settings_lock().value.clone();
        settings.download_concurrency = concurrency;
        settings.download_rate_limit_kib = rate_limit_kib;
        settings.close_to_tray = close_to_tray;
        self.settings_store.save(&settings)?;
        {
            let mut state = self.settings_lock();
            state.value = settings;
            state.error = None;
        }
        self.download_limits.update(concurrency, rate_limit_kib);
        self.snapshot()
    }

    pub async fn start_login(&self) -> Result<LoginChallenge, CoreError> {
        self.ensure_settings()?;
        self.auth.start_login().await
    }

    pub async fn poll_login(&self, login_id: u64) -> Result<LoginStatus, CoreError> {
        self.ensure_settings()?;
        let status = self.auth.poll_login(login_id).await?;
        if matches!(status, LoginStatus::Authenticated) {
            self.clear_account_views().await;
        }
        Ok(status)
    }

    pub fn cancel_login(&self, login_id: u64) {
        self.auth.cancel_login(login_id);
    }

    pub fn accounts(&self) -> Result<Vec<AccountView>, CoreError> {
        self.ensure_settings()?;
        self.auth.accounts()
    }

    pub async fn switch_account(&self, id: &str) -> Result<AppSnapshot, CoreError> {
        self.ensure_settings()?;
        self.auth.switch_account(id).await?;
        self.clear_account_views().await;
        self.snapshot()
    }

    async fn clear_account_views(&self) {
        self.cancel_offline_torrent_preview();
        if let Some(proxy) = self.video_proxy.get() {
            proxy.close_all().await;
        }
    }

    pub async fn logout(&self) -> Result<AppSnapshot, CoreError> {
        self.ensure_settings()?;
        self.auth.logout()?;
        self.clear_account_views().await;
        self.snapshot()
    }

    pub async fn list_files(&self, query: &FilesQuery) -> Result<CloudPage, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match list_files(&self.http, &access_token, query).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn search_files(&self, query: &SearchQuery) -> Result<CloudPage, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match search_files(&self.http, &access_token, query).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn file_detail(&self, file_id: &str) -> Result<FileDetail, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match get_file_detail(&self.http, &access_token, file_id).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn analyze_download_speed(
        &self,
        file_id: &str,
    ) -> Result<DownloadSpeedInfo, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match crate::files::analyze_download_speed(&self.http, &access_token, file_id).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn create_folder(
        &self,
        parent_id: &str,
        name: &str,
    ) -> Result<CreatedFolder, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match create_folder(&self.http, &access_token, parent_id, name).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn rename_file(&self, file_id: &str, name: &str) -> Result<UpdatedFile, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match rename_file(&self.http, &access_token, file_id, name).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn set_star(&self, file_id: &str, starred: bool) -> Result<UpdatedFile, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match set_star(&self.http, &access_token, file_id, starred).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn move_files(
        &self,
        file_ids: &[String],
        target_folder_id: &str,
    ) -> Result<BatchMutationResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match move_files(&self.http, &access_token, file_ids, target_folder_id).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn copy_files(
        &self,
        file_ids: &[String],
        target_folder_id: &str,
        deny_duplicate: bool,
    ) -> Result<BatchMutationResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match copy_files(
            &self.http,
            &access_token,
            file_ids,
            target_folder_id,
            deny_duplicate,
        )
        .await
        {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn delete_files(
        &self,
        file_ids: &[String],
        parent_id: &str,
    ) -> Result<BatchMutationResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match delete_files(&self.http, &access_token, file_ids, parent_id).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn list_recycle(&self, query: &RecycleQuery) -> Result<RecyclePage, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match list_recycle(&self.http, &access_token, query).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn restore_recycle(&self, tids: &[String]) -> Result<BatchMutationResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match restore_recycle(&self.http, &access_token, tids).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn restore_all_recycle(&self) -> Result<RestoreAllRecycleResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match restore_all_recycle(&self.http, &access_token).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn purge_recycle(&self, tids: &[String]) -> Result<BatchMutationResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match purge_recycle(&self.http, &access_token, tids).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn empty_recycle(&self) -> Result<(), CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match empty_recycle(&self.http, &access_token).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn list_offline_tasks(
        &self,
        query: &OfflineListQuery,
    ) -> Result<OfflineTaskPage, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match list_offline_tasks(&self.http, &access_token, query).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn offline_quota(&self) -> Result<OfflineQuota, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match get_offline_quota(&self.http, &access_token).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn add_offline_urls(
        &self,
        request: &AddOfflineUrlsRequest,
    ) -> Result<AddOfflineUrlsResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        let mut result = add_offline_urls(&self.http, &access_token, request).await?;
        // 多批次中的鉴权失败由结果携带，不能丢弃先前批次已经创建的任务。
        if result.error == Some(CoreError::AUTH_EXPIRED)
            && let Err(error) = self.auth.invalidate_token(&access_token)
        {
            result.error = Some(error);
        }
        Ok(result)
    }

    pub async fn delete_offline_task(
        &self,
        request: &DeleteOfflineTaskRequest,
    ) -> Result<(), CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match delete_offline_task(&self.http, &access_token, request).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn clear_offline_tasks(&self, flag: OfflineClearFlag) -> Result<(), CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match clear_offline_tasks(&self.http, &access_token, flag).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn add_offline_bt(
        &self,
        request: &AddOfflineBtRequest,
    ) -> Result<AddOfflineBtResult, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match add_offline_bt(&self.http, &access_token, request).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn preview_offline_bt(
        &self,
        request: &PreviewOfflineBtRequest,
    ) -> Result<TorrentPreview, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match preview_offline_bt(&self.http, &access_token, request).await {
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    pub async fn preview_offline_torrent_local(
        &self,
        request: &PreviewOfflineTorrentLocalRequest,
    ) -> Result<PreviewOfflineTorrentLocalResult, CoreError> {
        self.ensure_settings()?;
        let account = self.auth.account_context()?;
        let access_token = self
            .auth
            .for_account(account.clone())
            .access_token()
            .await?;
        let path = request.local_path.trim();
        if path.is_empty() || path.contains('\0') {
            return Err(CoreError::UPLOAD_PATH_INVALID);
        }
        let path_buf = std::path::PathBuf::from(path);
        let is_torrent = path_buf
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("torrent"))
            .unwrap_or(false);
        if !is_torrent {
            return Err(CoreError::INVALID_QUERY);
        }
        let wp_path_id = match request.wp_path_id.as_deref() {
            None | Some("") => "0",
            Some(id) => id,
        };
        let staged = match stage_local_file(&self.http, &access_token, &path_buf, wp_path_id).await
        {
            Ok(staged) => staged,
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let preview = match preview_offline_bt_with_pick(
            &self.http,
            &access_token,
            &staged.pick_code,
            &staged.sha1_hex,
        )
        .await
        {
            Ok(preview) => preview,
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let session_id = Uuid::new_v4().to_string();
        {
            let mut pending = self
                .pending_local_torrent
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            self.require_account(&account.id)?;
            *pending = Some((
                session_id.clone(),
                PendingLocalTorrent {
                    account_id: account.id,
                    pick_code: staged.pick_code,
                    sha1_hex: staged.sha1_hex,
                    wp_path_id: wp_path_id.to_owned(),
                    local_path: path.to_owned(),
                },
            ));
        }
        Ok(PreviewOfflineTorrentLocalResult {
            session_id,
            path: path.to_owned(),
            preview,
        })
    }

    pub async fn confirm_offline_torrent_local(
        &self,
        request: &ConfirmOfflineTorrentLocalRequest,
    ) -> Result<AddOfflineTorrentLocalOutcome, CoreError> {
        self.ensure_settings()?;
        let account = self.auth.account_context()?;
        let access_token = self
            .auth
            .for_account(account.clone())
            .access_token()
            .await?;
        let session_id = request.session_id.trim();
        if session_id.is_empty() {
            return Err(CoreError::INVALID_QUERY);
        }
        let pending = {
            let mut guard = self
                .pending_local_torrent
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            match guard.as_ref() {
                Some((id, staged)) if id == session_id && staged.account_id == account.id => {
                    guard.take()
                }
                _ => None,
            }
        };
        let Some((id, staged)) = pending else {
            return Err(CoreError::INVALID_QUERY);
        };
        let _ = id;
        match add_offline_bt_with_pick(
            &self.http,
            &access_token,
            &staged.pick_code,
            &staged.sha1_hex,
            &staged.wp_path_id,
            request.wanted.as_deref(),
        )
        .await
        {
            Ok(result) => Ok(AddOfflineTorrentLocalOutcome {
                path: staged.local_path,
                ok: true,
                result: Some(result),
                error: None,
            }),
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            Err(error) => Ok(AddOfflineTorrentLocalOutcome {
                path: staged.local_path,
                ok: false,
                result: None,
                error: Some(error),
            }),
        }
    }

    pub fn cancel_offline_torrent_preview(&self) {
        let mut guard = self
            .pending_local_torrent
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *guard = None;
    }

    pub async fn add_offline_torrent_local(
        &self,
        request: &AddOfflineTorrentLocalRequest,
    ) -> Result<AddOfflineTorrentLocalOutcome, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        let path = request.local_path.trim();
        if path.is_empty() || path.contains('\0') {
            return Ok(AddOfflineTorrentLocalOutcome {
                path: request.local_path.clone(),
                ok: false,
                result: None,
                error: Some(CoreError::UPLOAD_PATH_INVALID),
            });
        }
        let path_buf = std::path::PathBuf::from(path);
        let lower = path_buf
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("torrent"))
            .unwrap_or(false);
        if !lower {
            return Ok(AddOfflineTorrentLocalOutcome {
                path: path.to_owned(),
                ok: false,
                result: None,
                error: Some(CoreError::INVALID_QUERY),
            });
        }
        let wp_path_id = match request.wp_path_id.as_deref() {
            None | Some("") => "0",
            Some(id) => id,
        };
        let staged = match stage_local_file(&self.http, &access_token, &path_buf, wp_path_id).await
        {
            Ok(staged) => staged,
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                return Err(error);
            }
            Err(error) => {
                return Ok(AddOfflineTorrentLocalOutcome {
                    path: path.to_owned(),
                    ok: false,
                    result: None,
                    error: Some(error),
                });
            }
        };
        match add_offline_bt_with_pick(
            &self.http,
            &access_token,
            &staged.pick_code,
            &staged.sha1_hex,
            wp_path_id,
            request.wanted.as_deref(),
        )
        .await
        {
            Ok(result) => Ok(AddOfflineTorrentLocalOutcome {
                path: path.to_owned(),
                ok: true,
                result: Some(result),
                error: None,
            }),
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            Err(error) => Ok(AddOfflineTorrentLocalOutcome {
                path: path.to_owned(),
                ok: false,
                result: None,
                error: Some(error),
            }),
        }
    }

    pub async fn user_info(&self) -> Result<UserInfo, CoreError> {
        self.ensure_settings()?;
        let access_token = self.auth.access_token().await?;
        match get_user_info(&self.http, &access_token).await {
            Ok(info) => {
                self.auth.remember_user_info(&access_token, &info)?;
                Ok(info)
            }
            Err(error) if error == CoreError::AUTH_EXPIRED => {
                self.auth.invalidate_token(&access_token)?;
                Err(error)
            }
            result => result,
        }
    }

    fn require_account(&self, id: &str) -> Result<(), CoreError> {
        if self.auth.account_context()?.id != id {
            return Err(CoreError::AUTH_CANCELLED);
        }
        Ok(())
    }

    async fn ensure_video_proxy(&self) -> Result<Arc<crate::video_proxy::VideoProxy>, CoreError> {
        if let Some(proxy) = self.video_proxy.get() {
            return Ok(proxy.clone());
        }
        let proxy = crate::video_proxy::VideoProxy::start(self.http.clone()).await?;
        let _ = self.video_proxy.set(proxy.clone());
        Ok(proxy)
    }

    /// 打开视频播放：转码模式经 `/open/video/play` 选清晰度，源文件模式直接用
    /// 下载地址。真实地址只注册进本地代理，前端拿到 127.0.0.1 代理 URL。
    pub async fn video_open(
        &self,
        expected_account_id: &str,
        request: &crate::video_proxy::VideoOpenRequest,
    ) -> Result<crate::video_proxy::VideoOpenResult, CoreError> {
        self.ensure_settings()?;
        let account = self.auth.account_context()?;
        if account.id != expected_account_id {
            return Err(CoreError::AUTH_CANCELLED);
        }
        let access_token = self
            .auth
            .for_account(account.clone())
            .access_token()
            .await?;
        let proxy = self.ensure_video_proxy().await?;
        let file_id = request.file_id();
        // play/subtitle/progress 都以 pick_code 为参数（115-Desktop 1.5.6 静态取证）；
        // 展示模型不保留 pick_code，因此在 core 内按 file_id 解析一次。
        let source = crate::files::get_download_source(&self.http, &access_token, file_id).await?;
        let pick_code = source.pick_code.as_str();

        let (url, definition, definitions) = match request.mode() {
            crate::video_proxy::VideoMode::Source => {
                let url =
                    crate::files::get_download_url(&self.http, &access_token, &source).await?;
                (url, "源文件".to_owned(), vec!["源文件".to_owned()])
            }
            crate::video_proxy::VideoMode::Transcode => {
                let info =
                    crate::video::get_video_play_info(&self.http, &access_token, pick_code).await?;
                let definitions: Vec<String> = info
                    .sources
                    .iter()
                    .map(|source| source.definition.clone())
                    .collect();
                let chosen = match request.definition() {
                    Some(want) => info
                        .sources
                        .iter()
                        .find(|source| source.definition == want)
                        .ok_or(CoreError::INVALID_QUERY)?,
                    None => info.sources.first().ok_or(CoreError::INVALID_RESPONSE)?,
                };
                (chosen.url.clone(), chosen.definition.clone(), definitions)
            }
        };

        let (session_id, proxy_url) = proxy.open(&url).await?;
        // 字幕：取列表并把带 URL 的条目登记进会话经代理下发；失败不打断播放。
        let subtitles =
            match crate::video::get_video_subtitle_list(&self.http, &access_token, pick_code).await
            {
                Ok(list) => {
                    let mut tracks = Vec::new();
                    for subtitle in list {
                        let Some(remote) = subtitle.url else {
                            continue;
                        };
                        match proxy.register_subtitle(&session_id, &remote).await {
                            Ok(proxy_path) => tracks.push(crate::video_proxy::ProxySubtitle {
                                sid: subtitle.sid,
                                name: subtitle.name,
                                url: proxy_path,
                                language: subtitle.language,
                            }),
                            Err(_) => continue,
                        }
                    }
                    tracks
                }
                Err(_) => Vec::new(),
            };
        // 续播进度读取失败不打断播放。
        let resume_seconds = crate::video::get_video_progress(&self.http, &access_token, pick_code)
            .await
            .ok()
            .flatten();
        if let Err(error) = self.require_account(&account.id) {
            proxy.close(&session_id).await;
            return Err(error);
        }
        Ok(crate::video_proxy::VideoOpenResult {
            session_id,
            url: proxy_url,
            definition,
            definitions,
            resume_seconds,
            subtitles,
        })
    }

    /// 保存观看进度；pick_code 在 core 内由 file_id 解析，不进入 IPC。
    pub async fn video_save_progress(
        &self,
        expected_account_id: &str,
        file_id: &str,
        position_seconds: u64,
        watch_end: bool,
    ) -> Result<(), CoreError> {
        self.ensure_settings()?;
        let account = self.auth.account_context()?;
        if account.id != expected_account_id {
            return Err(CoreError::AUTH_CANCELLED);
        }
        let access_token = self.auth.for_account(account).access_token().await?;
        let source = crate::files::get_download_source(&self.http, &access_token, file_id).await?;
        crate::video::save_video_progress(
            &self.http,
            &access_token,
            &source.pick_code,
            position_seconds,
            watch_end,
        )
        .await
    }

    pub async fn video_close(&self, session_id: &str) {
        if let Some(proxy) = self.video_proxy.get() {
            proxy.close(session_id).await;
        }
    }

    fn ensure_settings(&self) -> Result<(), CoreError> {
        match self.settings_lock().error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn settings_lock(&self) -> std::sync::MutexGuard<'_, SettingsState> {
        self.settings
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

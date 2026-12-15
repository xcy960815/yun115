use crate::account_transfers::AccountTransfers;
use crate::{
    AddOfflineBtRequest, AddOfflineBtResult, AddOfflineTorrentLocalOutcome, AddOfflineUrlsRequest,
    AddOfflineUrlsResult, AppCore, BatchDownloadItem, BatchDownloadOutcome, BatchMutationResult,
    CloudPage, ConfirmOfflineTorrentLocalRequest, CoreError, CreatedFolder,
    DeleteOfflineTaskRequest, DownloadSpeedInfo, DownloadTaskView, ExpandLocalPathsResult,
    FileDetail, FilesQuery, FolderDownloadPlan, LoginChallenge, LoginStatus, OfflineClearFlag,
    OfflineListQuery, OfflineQuota, OfflineTaskPage, PreviewOfflineBtRequest,
    PreviewOfflineTorrentLocalRequest, PreviewOfflineTorrentLocalResult, RecyclePage, RecycleQuery,
    RestoreAllRecycleResult, SearchQuery, TorrentPreview, UpdatedFile, UploadEnqueueOutcome,
    UploadItem, UploadTaskView, UserInfo, expand_local_paths,
};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    app_version: &'static str,
    core_version: &'static str,
    authenticated: bool,
    active_account_id: Option<String>,
    download_concurrency: u8,
    download_rate_limit_kib: u32,
    close_to_tray: bool,
}

impl Bootstrap {
    fn from_snapshot(snapshot: crate::AppSnapshot) -> Self {
        Self {
            app_version: env!("CARGO_PKG_VERSION"),
            core_version: env!("CARGO_PKG_VERSION"),
            authenticated: snapshot.authenticated,
            active_account_id: snapshot.active_account_id,
            download_concurrency: snapshot.download_concurrency,
            download_rate_limit_kib: snapshot.download_rate_limit_kib,
            close_to_tray: snapshot.close_to_tray,
        }
    }
}

#[tauri::command]
pub fn app_bootstrap(core: State<'_, AppCore>) -> Result<Bootstrap, CoreError> {
    Ok(Bootstrap::from_snapshot(core.snapshot()?))
}

#[tauri::command]
pub fn save_download_settings(
    app: tauri::AppHandle,
    core: State<'_, AppCore>,
    concurrency: u8,
    rate_limit_kib: u32,
    close_to_tray: bool,
) -> Result<Bootstrap, CoreError> {
    let snapshot = core.save_download_settings(concurrency, rate_limit_kib, close_to_tray)?;
    crate::tray::update_tray_menu(&app);
    Ok(Bootstrap::from_snapshot(snapshot))
}

#[tauri::command]
pub async fn start_login(core: State<'_, AppCore>) -> Result<LoginChallenge, CoreError> {
    core.start_login().await
}

#[tauri::command]
pub async fn poll_login(core: State<'_, AppCore>, login_id: u64) -> Result<LoginStatus, CoreError> {
    core.poll_login(login_id).await
}

#[tauri::command]
pub fn cancel_login(core: State<'_, AppCore>, login_id: u64) {
    core.cancel_login(login_id);
}

#[tauri::command]
pub async fn logout(
    core: State<'_, AppCore>,
    transfers: State<'_, AccountTransfers>,
) -> Result<Bootstrap, CoreError> {
    match transfers.current() {
        Ok(managers) => {
            let _ = managers.downloads.pause_all().await;
            let _ = managers.uploads.pause_all().await;
        }
        Err(error) if error == CoreError::AUTH_REQUIRED => {}
        Err(error) => return Err(error),
    }
    Ok(Bootstrap::from_snapshot(core.logout().await?))
}

#[tauri::command]
pub fn saved_accounts(core: State<'_, AppCore>) -> Result<Vec<crate::AccountView>, CoreError> {
    core.accounts()
}

#[tauri::command]
pub async fn switch_account(
    core: State<'_, AppCore>,
    account_id: String,
) -> Result<Bootstrap, CoreError> {
    Ok(Bootstrap::from_snapshot(
        core.switch_account(&account_id).await?,
    ))
}

#[tauri::command]
pub async fn list_files(
    core: State<'_, AppCore>,
    query: FilesQuery,
) -> Result<CloudPage, CoreError> {
    core.list_files(&query).await
}

#[tauri::command]
pub async fn search_files(
    core: State<'_, AppCore>,
    query: SearchQuery,
) -> Result<CloudPage, CoreError> {
    core.search_files(&query).await
}

#[tauri::command]
pub async fn file_detail(
    core: State<'_, AppCore>,
    file_id: String,
) -> Result<FileDetail, CoreError> {
    core.file_detail(&file_id).await
}

#[tauri::command]
pub async fn analyze_download_speed(
    core: State<'_, AppCore>,
    file_id: String,
) -> Result<DownloadSpeedInfo, CoreError> {
    core.analyze_download_speed(&file_id).await
}

#[tauri::command]
pub async fn plan_folder_download(
    core: State<'_, AppCore>,
    folder_id: String,
) -> Result<FolderDownloadPlan, CoreError> {
    core.plan_folder_download(&folder_id).await
}

#[tauri::command]
pub async fn download_file(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    file_id: String,
    destination: String,
) -> Result<DownloadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .enqueue(&file_id, &destination)
        .await
}

#[tauri::command]
pub async fn download_batch(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    destination_directory: String,
    items: Vec<BatchDownloadItem>,
) -> Result<Vec<BatchDownloadOutcome>, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .enqueue_batch(&destination_directory, items)
        .await
}

#[tauri::command]
pub async fn download_pause(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<DownloadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .pause(&task_id)
        .await
}

#[tauri::command]
pub async fn download_resume(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<DownloadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .resume(&task_id)
        .await
}

#[tauri::command]
pub async fn download_cancel(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<DownloadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .cancel(&task_id)
        .await
}

#[tauri::command]
pub async fn download_retry(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<DownloadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .retry(&task_id)
        .await
}

#[tauri::command]
pub async fn download_snapshot(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<DownloadTaskView>, CoreError> {
    match transfers.current_for(&account_id) {
        Ok(manager) => Ok(manager.downloads.snapshot().await),
        Err(error) if error == CoreError::AUTH_REQUIRED => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub async fn download_remove_tasks(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_ids: Vec<String>,
    delete_file: bool,
) -> Result<Vec<String>, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .remove_tasks(&task_ids, delete_file)
        .await
}

#[tauri::command]
pub async fn download_clear_completed(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<String>, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .clear_completed()
        .await
}

#[tauri::command]
pub async fn download_pause_all(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<DownloadTaskView>, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .pause_all()
        .await
}

#[tauri::command]
pub async fn download_start_all(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<DownloadTaskView>, CoreError> {
    transfers
        .current_for(&account_id)?
        .downloads
        .start_all()
        .await
}

#[tauri::command]
pub async fn create_folder(
    core: State<'_, AppCore>,
    parent_id: String,
    name: String,
) -> Result<CreatedFolder, CoreError> {
    core.create_folder(&parent_id, &name).await
}

#[tauri::command]
pub async fn rename_file(
    core: State<'_, AppCore>,
    file_id: String,
    name: String,
) -> Result<UpdatedFile, CoreError> {
    core.rename_file(&file_id, &name).await
}

#[tauri::command]
pub async fn set_star(
    core: State<'_, AppCore>,
    file_id: String,
    starred: bool,
) -> Result<UpdatedFile, CoreError> {
    core.set_star(&file_id, starred).await
}

#[tauri::command]
pub async fn move_files(
    core: State<'_, AppCore>,
    file_ids: Vec<String>,
    target_folder_id: String,
) -> Result<BatchMutationResult, CoreError> {
    core.move_files(&file_ids, &target_folder_id).await
}

#[tauri::command]
pub async fn copy_files(
    core: State<'_, AppCore>,
    file_ids: Vec<String>,
    target_folder_id: String,
    deny_duplicate: bool,
) -> Result<BatchMutationResult, CoreError> {
    core.copy_files(&file_ids, &target_folder_id, deny_duplicate)
        .await
}

#[tauri::command]
pub async fn delete_files(
    core: State<'_, AppCore>,
    file_ids: Vec<String>,
    parent_id: String,
) -> Result<BatchMutationResult, CoreError> {
    core.delete_files(&file_ids, &parent_id).await
}

#[tauri::command]
pub async fn list_recycle(
    core: State<'_, AppCore>,
    query: RecycleQuery,
) -> Result<RecyclePage, CoreError> {
    core.list_recycle(&query).await
}

#[tauri::command]
pub async fn restore_recycle(
    core: State<'_, AppCore>,
    tids: Vec<String>,
) -> Result<BatchMutationResult, CoreError> {
    core.restore_recycle(&tids).await
}

#[tauri::command]
pub async fn restore_all_recycle(
    core: State<'_, AppCore>,
) -> Result<RestoreAllRecycleResult, CoreError> {
    core.restore_all_recycle().await
}

#[tauri::command]
pub async fn purge_recycle(
    core: State<'_, AppCore>,
    tids: Vec<String>,
) -> Result<BatchMutationResult, CoreError> {
    core.purge_recycle(&tids).await
}

#[tauri::command]
pub async fn empty_recycle(core: State<'_, AppCore>) -> Result<(), CoreError> {
    core.empty_recycle().await
}

#[tauri::command]
pub async fn user_info(core: State<'_, AppCore>) -> Result<UserInfo, CoreError> {
    core.user_info().await
}

#[tauri::command]
pub async fn video_open(
    core: State<'_, AppCore>,
    account_id: String,
    request: crate::video_proxy::VideoOpenRequest,
) -> Result<crate::video_proxy::VideoOpenResult, CoreError> {
    core.video_open(&account_id, &request).await
}

#[tauri::command]
pub async fn video_save_progress(
    core: State<'_, AppCore>,
    account_id: String,
    file_id: String,
    position_seconds: u64,
    watch_end: bool,
) -> Result<(), CoreError> {
    core.video_save_progress(&account_id, &file_id, position_seconds, watch_end)
        .await
}

#[tauri::command]
pub async fn video_close(core: State<'_, AppCore>, session_id: String) -> Result<(), CoreError> {
    core.video_close(&session_id).await;
    Ok(())
}

/// 取走冷启动或事件到达时缓存的 magnet 链接；可与 `offline:magnet` 事件并用。
#[tauri::command]
pub fn take_pending_magnets(
    state: State<'_, crate::magnet_deep_link::PendingMagnetUrls>,
) -> Result<Vec<String>, CoreError> {
    Ok(crate::magnet_deep_link::take_pending(&state))
}

#[tauri::command]
pub async fn list_offline_tasks(
    core: State<'_, AppCore>,
    query: OfflineListQuery,
) -> Result<OfflineTaskPage, CoreError> {
    core.list_offline_tasks(&query).await
}

#[tauri::command]
pub async fn offline_quota(core: State<'_, AppCore>) -> Result<OfflineQuota, CoreError> {
    core.offline_quota().await
}

#[tauri::command]
pub async fn add_offline_urls(
    core: State<'_, AppCore>,
    request: AddOfflineUrlsRequest,
) -> Result<AddOfflineUrlsResult, CoreError> {
    core.add_offline_urls(&request).await
}

#[tauri::command]
pub async fn delete_offline_task(
    core: State<'_, AppCore>,
    request: DeleteOfflineTaskRequest,
) -> Result<(), CoreError> {
    core.delete_offline_task(&request).await
}

#[tauri::command]
pub async fn clear_offline_tasks(
    core: State<'_, AppCore>,
    flag: OfflineClearFlag,
) -> Result<(), CoreError> {
    core.clear_offline_tasks(flag).await
}

#[tauri::command]
pub async fn read_local_text_file(path: String) -> Result<String, CoreError> {
    crate::offline::read_local_text_file(&path).await
}

#[tauri::command]
pub async fn write_local_text_file(path: String, content: String) -> Result<(), CoreError> {
    crate::offline::write_local_text_file(&path, &content).await
}

#[tauri::command]
pub async fn add_offline_bt(
    core: State<'_, AppCore>,
    request: AddOfflineBtRequest,
) -> Result<AddOfflineBtResult, CoreError> {
    core.add_offline_bt(&request).await
}

#[tauri::command]
pub async fn preview_offline_bt(
    core: State<'_, AppCore>,
    request: PreviewOfflineBtRequest,
) -> Result<TorrentPreview, CoreError> {
    core.preview_offline_bt(&request).await
}

#[tauri::command]
pub async fn preview_offline_torrent_local(
    core: State<'_, AppCore>,
    request: PreviewOfflineTorrentLocalRequest,
) -> Result<PreviewOfflineTorrentLocalResult, CoreError> {
    core.preview_offline_torrent_local(&request).await
}

#[tauri::command]
pub async fn confirm_offline_torrent_local(
    core: State<'_, AppCore>,
    request: ConfirmOfflineTorrentLocalRequest,
) -> Result<AddOfflineTorrentLocalOutcome, CoreError> {
    core.confirm_offline_torrent_local(&request).await
}

#[tauri::command]
pub fn cancel_offline_torrent_preview(core: State<'_, AppCore>) -> Result<(), CoreError> {
    core.cancel_offline_torrent_preview();
    Ok(())
}

#[tauri::command]
pub fn upload_expand_paths(paths: Vec<String>) -> Result<ExpandLocalPathsResult, CoreError> {
    expand_local_paths(paths)
}

#[tauri::command]
pub async fn upload_enqueue(
    core: State<'_, AppCore>,
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    target_folder_id: String,
    items: Vec<UploadItem>,
) -> Result<Vec<UploadEnqueueOutcome>, CoreError> {
    let managers = transfers.current_for(&account_id)?;
    let access_token = managers.auth.access_token().await?;
    managers
        .uploads
        .enqueue_paths(&core.http_client(), &access_token, &target_folder_id, items)
        .await
}

#[tauri::command]
pub async fn upload_snapshot(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<UploadTaskView>, CoreError> {
    match transfers.current_for(&account_id) {
        Ok(manager) => Ok(manager.uploads.snapshot().await),
        Err(error) if error == CoreError::AUTH_REQUIRED => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub async fn upload_pause(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<UploadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .pause(&task_id)
        .await
}

#[tauri::command]
pub async fn upload_resume(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<UploadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .resume(&task_id)
        .await
}

#[tauri::command]
pub async fn upload_cancel(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<UploadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .cancel(&task_id)
        .await
}

#[tauri::command]
pub async fn upload_retry(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_id: String,
) -> Result<UploadTaskView, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .retry(&task_id)
        .await
}

#[tauri::command]
pub async fn upload_remove_tasks(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
    task_ids: Vec<String>,
) -> Result<Vec<String>, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .remove_tasks(&task_ids)
        .await
}

#[tauri::command]
pub async fn upload_clear_completed(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<String>, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .clear_completed()
        .await
}

#[tauri::command]
pub async fn upload_pause_all(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<UploadTaskView>, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .pause_all()
        .await
}

#[tauri::command]
pub async fn upload_start_all(
    transfers: State<'_, AccountTransfers>,
    account_id: String,
) -> Result<Vec<UploadTaskView>, CoreError> {
    transfers
        .current_for(&account_id)?
        .uploads
        .start_all()
        .await
}

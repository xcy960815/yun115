mod account_transfers;
mod app;
mod auth;
mod clock;
mod commands;
mod download;
mod error;
pub mod files;
mod http;
mod json;
pub mod keychain;
mod magnet_deep_link;
mod offline;
mod plan;
mod storage;
mod tray;
mod upload;
mod user;
/// 播放地址只在本 crate 内流转；前端经 `video_proxy` 的本地代理播放。
pub mod video;
pub mod video_proxy;

pub use app::{AppCore, AppSnapshot};
pub use auth::{AccountView, AuthStatus, LoginChallenge, LoginStatus};
pub use download::{
    BatchDownloadItem, BatchDownloadOutcome, DownloadLimits, DownloadManager, DownloadSink,
    DownloadStatus, DownloadTaskView,
};
pub use error::CoreError;
pub use files::{
    BatchMutationResult, CloudFile, CloudPage, CloudPath, CreatedFolder, DownloadSpeedInfo,
    FileDetail, FileFilter, FileOrder, FilesQuery, ItemOutcome, RecycleItem, RecyclePage,
    RecycleQuery, RestoreAllRecycleResult, SearchQuery, UpdatedFile,
};
pub use offline::{
    AddOfflineBtRequest, AddOfflineBtResult, AddOfflineTorrentLocalOutcome,
    AddOfflineTorrentLocalRequest, AddOfflineUrlOutcome, AddOfflineUrlStatus,
    AddOfflineUrlsRequest, AddOfflineUrlsResult, ConfirmOfflineTorrentLocalRequest,
    DeleteOfflineTaskRequest, OfflineClearFlag, OfflineListQuery, OfflineQuota, OfflineTask,
    OfflineTaskPage, PreviewOfflineBtRequest, PreviewOfflineTorrentLocalRequest,
    PreviewOfflineTorrentLocalResult, TorrentFileEntry, TorrentPreview,
};
pub use plan::{FolderDownloadPlan, FolderPlanFile};
pub use upload::{
    ExpandLocalPathsResult, StagedCloudFile, UploadEnqueueOutcome, UploadItem, UploadManager,
    UploadStatus, UploadTaskView, expand_local_paths,
};
pub use user::UserInfo;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // deep-link feature 已把二次启动的 URL 转给主实例；这里只负责亮窗。
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            app.manage(magnet_deep_link::PendingMagnetUrls::default());
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let handle = app.handle().clone();
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    magnet_deep_link::ingest_magnet_urls(&handle, &urls);
                }
                app.deep_link().on_open_url(move |event| {
                    magnet_deep_link::ingest_magnet_urls(&handle, &event.urls());
                });
            }
            let data_directory = app.path().app_data_dir()?;
            let core = AppCore::new(data_directory.clone())?;
            let transfers = account_transfers::AccountTransfers::new(
                core.auth().clone(),
                core.http_client(),
                core.download_limits(),
                data_directory,
                app.handle().clone(),
            );
            // 仅在已恢复账号存在时恢复它的任务；无账号不读取旧任务或请求云端。
            if core.auth().ensure_restored().unwrap_or(false) {
                let _ = transfers.current();
            }
            app.manage(core);
            app.manage(transfers);

            if let Some(main_window) = app.get_webview_window("main") {
                let app_handle = app.handle().clone();
                main_window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let close_to_tray = app_handle
                            .try_state::<AppCore>()
                            .and_then(|core| core.close_to_tray().ok())
                            .unwrap_or(true);
                        api.prevent_close();
                        if close_to_tray {
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let _ = window.hide();
                            }
                        } else {
                            app_handle.exit(0);
                        }
                    }
                });
            }

            tray::setup_tray(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_bootstrap,
            commands::save_download_settings,
            commands::start_login,
            commands::poll_login,
            commands::cancel_login,
            commands::logout,
            commands::saved_accounts,
            commands::switch_account,
            commands::list_files,
            commands::search_files,
            commands::file_detail,
            commands::analyze_download_speed,
            commands::create_folder,
            commands::rename_file,
            commands::set_star,
            commands::move_files,
            commands::copy_files,
            commands::delete_files,
            commands::list_recycle,
            commands::restore_recycle,
            commands::restore_all_recycle,
            commands::purge_recycle,
            commands::empty_recycle,
            commands::user_info,
            commands::list_offline_tasks,
            commands::offline_quota,
            commands::add_offline_urls,
            commands::delete_offline_task,
            commands::clear_offline_tasks,
            commands::read_local_text_file,
            commands::write_local_text_file,
            commands::add_offline_bt,
            commands::preview_offline_bt,
            commands::preview_offline_torrent_local,
            commands::confirm_offline_torrent_local,
            commands::cancel_offline_torrent_preview,
            commands::add_offline_torrent_local,
            commands::upload_expand_paths,
            commands::upload_enqueue,
            commands::upload_snapshot,
            commands::upload_pause,
            commands::upload_resume,
            commands::upload_cancel,
            commands::upload_retry,
            commands::upload_remove_tasks,
            commands::upload_clear_completed,
            commands::upload_pause_all,
            commands::upload_start_all,
            commands::plan_folder_download,
            commands::download_file,
            commands::download_batch,
            commands::download_pause,
            commands::download_resume,
            commands::download_cancel,
            commands::download_retry,
            commands::download_snapshot,
            commands::download_remove_tasks,
            commands::download_clear_completed,
            commands::download_pause_all,
            commands::download_start_all,
            commands::video_open,
            commands::video_save_progress,
            commands::video_close,
            commands::take_pending_magnets,
        ])
        .build(tauri::generate_context!())
        .expect("Yun115 启动失败")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main_window(app_handle);
            }
        });
}

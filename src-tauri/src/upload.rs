//! 官方 Open API 本地文件上传。
//!
//! 端点与字段已对照 115-Desktop 1.5.6 编译产物核实（`app.cpython-311-darwin.so`，
//! SHA-256 42d09752…；证据与置信级别见 docs/archive/analysis/upload.md）：init 参数
//! `file_name/file_size/target/fileid/preid/pick_code/sign_key/sign_val`（原应用
//! 另发送取值 -1/0/1/2 的 `topupload`，语义未证实，本实现不发送）；`target`
//! 必须 `U_1_` 开头；预哈希 128 KiB；status 2 秒传、6/7/8 触发 sign_check 二次
//! 认证；resume 参数 `file_size/target/fileid/pick_code`。OSS 回调结果内嵌在
//! PUT/complete 的响应体（`state/data/pick_code`），回调失败时 OSS 返回 203，
//! 必须显式校验。OSS 落地使用 STS 临时凭证 + 经典 OSS HMAC-SHA1 签名（含回调头），
//! 不引入 Cookie / 非开放接口。
//!
//! 文件夹保留相对目录；任务与已确认分片持久化。暂停中断当前 worker，继续时
//! 重新鉴权、初始化并核对远端分片；旧 worker 退出前不重新领取同一任务。
//! 尚无按错误类别自动刷新 STS 的重试机；每次运行重新取 token。

use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock, watch};
use uuid::Uuid;

use crate::auth::AuthManager;
use crate::clock::now_ms;
use crate::error::CoreError;
use crate::http::{
    HttpClient, UPLOAD_GET_TOKEN_URL, UPLOAD_INIT_URL, UPLOAD_RESUME_URL, read_envelope,
    unwrap_envelope,
};
use crate::json;
use crate::storage::{ensure_private_directory, write_json_atomic};

type HmacSha1 = Hmac<Sha1>;

const PRE_HASH_BYTES: u64 = 128 * 1024;
const DEFAULT_PART_SIZE: u64 = 20 * 1024 * 1024;
const MAX_UPLOAD_BATCH: usize = 100;
/// 展开本地目录时额外扫描上限，避免在超大目录树上卡住。
const MAX_UPLOAD_EXPAND_DIRS: usize = 500;
const MAX_UPLOAD_EXPAND_DEPTH: usize = 32;
const MAX_CONCURRENT_UPLOADS: usize = 1;
const OSS_REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

pub type UploadSink = Arc<dyn Fn(UploadTaskView) + Send + Sync + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadStatus {
    Queued,
    Hashing,
    Uploading,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

impl UploadStatus {
    fn is_running(self) -> bool {
        matches!(self, Self::Hashing | Self::Uploading)
    }

    fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadTaskView {
    pub id: String,
    pub file_name: String,
    /// 相对拖放根的展示路径；直接拖入的文件为空。
    pub relative_path: String,
    pub local_path: String,
    pub target_folder_id: String,
    pub status: UploadStatus,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: u64,
    pub created_at: i64,
    /// 秒传成功时为 true。
    pub instant: bool,
    pub error: Option<CoreError>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadEnqueueOutcome {
    pub path: String,
    pub task: Option<UploadTaskView>,
    pub error: Option<CoreError>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandedFile {
    /// 本地绝对路径。
    pub path: String,
    /// 相对拖放根的展示路径；直接拖入的文件为空（展示用文件名）。
    pub relative_path: String,
    /// 该文件应落在的相对目录（空串表示目标根目录本身）。
    pub relative_dir: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandLocalPathsResult {
    pub files: Vec<ExpandedFile>,
    /// 需要在云端创建的相对目录（已按深度排序，父目录在前）。
    pub folders: Vec<String>,
    pub truncated: bool,
    pub scanned_dirs: u32,
    pub skipped: u32,
}

const TASKS_DIRECTORY: &str = "uploads";
const TASKS_FILE: &str = "tasks.json";
const TASKS_TEMP_FILE: &str = ".tasks.json.tmp";
const TASKS_VERSION: u32 = 1;
/// 只清理最旧的终态记录，任务文件不会随使用时长无限增长。
const MAX_TASK_RECORDS: usize = 200;

/// 上传任务记录：只含恢复与展示所需元数据，不含 pick_code/SHA-1/凭证。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskRecord {
    id: String,
    file_name: String,
    relative_path: String,
    local_path: String,
    target_folder_id: String,
    bytes_total: u64,
    status: UploadStatus,
    error_code: Option<String>,
    created_at: i64,
    #[serde(default)]
    upload_id: Option<String>,
    #[serde(default)]
    uploaded_parts: Vec<UploadPart>,
    #[serde(default)]
    part_size: Option<u64>,
    #[serde(default)]
    source_mtime_ns: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskFile {
    version: u32,
    tasks: Vec<TaskRecord>,
}

/// 一个待上传项：本地路径 + 相对目录（结构化上传）。
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadItem {
    pub local_path: String,
    /// 空串表示直接落在目标目录。
    #[serde(default)]
    pub relative_dir: String,
    /// 展示用相对路径；空串时展示文件名。
    #[serde(default)]
    pub relative_path: String,
}

struct UploadTask {
    id: String,
    file_name: String,
    /// 相对拖放根的路径；空串表示直接拖入的文件。
    relative_path: String,
    local_path: PathBuf,
    target_folder_id: String,
    bytes_total: u64,
    state: AsyncMutex<UploadTaskState>,
    /// 停止信号在旧 worker 退出前保持置位；继续只入队，由新 worker 重置。
    stop: watch::Sender<bool>,
    created_at: i64,
}

struct UploadTaskState {
    status: UploadStatus,
    /// 已移出队列；在途回调不再发事件，避免任务在界面上复活。
    removed: bool,
    worker_running: bool,
    bytes_done: u64,
    speed_bps: u64,
    last_speed_at: Option<Instant>,
    last_speed_bytes: u64,
    instant: bool,
    error: Option<CoreError>,
    /// 非秒传 init 返回的 pick_code；重试时可先 resume。
    pick_code: Option<String>,
    file_sha1: Option<String>,
    /// 分片续传态：OSS upload_id 与已传分片。pick_code/bucket/callback 不落盘，
    /// 重试时经 init+resume 重新取得；upload_id 无 STS 凭证不可单独使用，
    /// 性质等同下载侧的本地 .part 文件。
    upload_id: Option<String>,
    uploaded_parts: Vec<UploadPart>,
    part_size: Option<u64>,
    /// 已确认分片对应文件的完整 mtime；变化说明续传态作废。
    source_mtime_ns: Option<i64>,
}

/// 单个已上传分片（part_number 从 1 起，etag 为 OSS 响应头原值）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct UploadPart {
    pub number: i32,
    pub etag: String,
}

impl UploadTask {
    async fn prepare_source(&self) -> Result<(), CoreError> {
        let metadata =
            std::fs::metadata(&self.local_path).map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
        if !metadata.is_file() || metadata.len() != self.bytes_total {
            return Err(CoreError::UPLOAD_PATH_INVALID);
        }
        let mut state = self.state.lock().await;
        let modified = mtime_of(&metadata);
        if state.source_mtime_ns != Some(modified) {
            // 文件已改动或记录仍用旧版的亚秒时间：不能混用旧文件的分片。
            state.upload_id = None;
            state.uploaded_parts.clear();
            state.part_size = None;
            state.pick_code = None;
            state.bytes_done = 0;
        }
        state.source_mtime_ns = Some(modified);
        Ok(())
    }

    async fn run_until_stopped(
        &self,
        upload: impl std::future::Future<Output = Result<(), CoreError>>,
    ) -> Result<(), CoreError> {
        tokio::select! {
            biased;
            // 覆盖鉴权、哈希和在途 HTTP；丢弃请求后才释放 worker 所有权。
            _ = wait_for_upload_stop(self.stop.subscribe()) => Ok(()),
            result = upload => result,
        }
    }

    fn view(&self) -> UploadTaskView {
        // 同步读取需阻塞；任务状态锁持有时间极短。
        let state = self.state.try_lock().ok();
        match state {
            Some(state) => UploadTaskView {
                id: self.id.clone(),
                file_name: self.file_name.clone(),
                relative_path: self.relative_path.clone(),
                local_path: self.local_path.to_string_lossy().into_owned(),
                target_folder_id: self.target_folder_id.clone(),
                status: state.status,
                bytes_done: state.bytes_done,
                bytes_total: self.bytes_total,
                speed_bps: state.speed_bps,
                created_at: self.created_at,
                instant: state.instant,
                error: state.error,
            },
            None => UploadTaskView {
                id: self.id.clone(),
                file_name: self.file_name.clone(),
                relative_path: self.relative_path.clone(),
                local_path: self.local_path.to_string_lossy().into_owned(),
                target_folder_id: self.target_folder_id.clone(),
                status: UploadStatus::Uploading,
                bytes_done: 0,
                bytes_total: self.bytes_total,
                speed_bps: 0,
                created_at: self.created_at,
                instant: false,
                error: None,
            },
        }
    }

    async fn view_async(&self) -> UploadTaskView {
        let state = self.state.lock().await;
        UploadTaskView {
            id: self.id.clone(),
            file_name: self.file_name.clone(),
            relative_path: self.relative_path.clone(),
            local_path: self.local_path.to_string_lossy().into_owned(),
            target_folder_id: self.target_folder_id.clone(),
            status: state.status,
            bytes_done: state.bytes_done,
            bytes_total: self.bytes_total,
            speed_bps: state.speed_bps,
            created_at: self.created_at,
            instant: state.instant,
            error: state.error,
        }
    }

    fn emit(&self, sink: &UploadSink, view: UploadTaskView) {
        sink(view);
    }

    async fn set_status(&self, sink: &UploadSink, status: UploadStatus) {
        {
            let mut state = self.state.lock().await;
            if !state.status.is_running() {
                return;
            }
            state.status = status;
            if status != UploadStatus::Uploading {
                state.speed_bps = 0;
                state.last_speed_at = None;
                state.last_speed_bytes = 0;
            }
            if status == UploadStatus::Uploading && state.last_speed_at.is_none() {
                state.last_speed_at = Some(Instant::now());
                state.last_speed_bytes = state.bytes_done;
            }
            if !matches!(status, UploadStatus::Failed) {
                state.error = None;
            }
        }
        let view = self.view_async().await;
        let removed = self.state.lock().await.removed;
        if !removed {
            self.emit(sink, view);
        }
    }

    async fn set_progress(&self, sink: &UploadSink, bytes_done: u64, status: UploadStatus) {
        {
            let mut state = self.state.lock().await;
            if !state.status.is_running() {
                return;
            }
            let bytes_done = bytes_done.min(self.bytes_total);
            if status == UploadStatus::Uploading && bytes_done > state.last_speed_bytes {
                let now = Instant::now();
                match state.last_speed_at {
                    Some(last) => {
                        let elapsed = now.saturating_duration_since(last).as_secs_f64();
                        if elapsed > 0.05 {
                            let delta = bytes_done - state.last_speed_bytes;
                            state.speed_bps = (delta as f64 / elapsed).round() as u64;
                            state.last_speed_at = Some(now);
                            state.last_speed_bytes = bytes_done;
                        }
                    }
                    None => {
                        state.last_speed_at = Some(now);
                        state.last_speed_bytes = bytes_done;
                    }
                }
            } else if status != UploadStatus::Uploading {
                state.speed_bps = 0;
                state.last_speed_at = None;
                state.last_speed_bytes = 0;
            }
            state.bytes_done = bytes_done;
            state.status = status;
        }
        let view = self.view_async().await;
        let removed = self.state.lock().await.removed;
        if !removed {
            self.emit(sink, view);
        }
    }

    async fn set_failed(&self, sink: &UploadSink, error: CoreError) {
        {
            let mut state = self.state.lock().await;
            if !state.status.is_running() {
                return;
            }
            state.status = UploadStatus::Failed;
            state.speed_bps = 0;
            state.last_speed_at = None;
            state.last_speed_bytes = 0;
            state.error = Some(error);
        }
        let view = self.view_async().await;
        let removed = self.state.lock().await.removed;
        if !removed {
            self.emit(sink, view);
        }
    }

    async fn set_completed(&self, sink: &UploadSink, instant: bool) {
        {
            let mut state = self.state.lock().await;
            if !state.status.is_running() {
                return;
            }
            state.status = UploadStatus::Completed;
            state.bytes_done = self.bytes_total;
            state.speed_bps = 0;
            state.last_speed_at = None;
            state.last_speed_bytes = 0;
            state.instant = instant;
            state.error = None;
            // 上传已确认，分片续传态作废。
            state.upload_id = None;
            state.uploaded_parts.clear();
            state.part_size = None;
        }
        let view = self.view_async().await;
        let removed = self.state.lock().await.removed;
        if !removed {
            self.emit(sink, view);
        }
    }

    fn is_stopped(&self) -> bool {
        *self.stop.borrow()
    }

    /// 同步读取任务是否终态；状态锁持有时间极短，取不到按进行中处理。
    fn is_state_terminal(&self) -> bool {
        self.state
            .try_lock()
            .map(|state| state.status.is_terminal())
            .unwrap_or(false)
    }

    /// 同一本地文件落到同一云端目录视为冲突，避免并发重复上传。
    fn conflicts_with(&self, local_path: &str, folder_id: &str) -> bool {
        self.local_path.as_os_str() == local_path && self.target_folder_id == folder_id
    }
}

struct ManagerInner {
    auth: Arc<AuthManager>,
    http: HttpClient,
    tasks: RwLock<HashMap<String, Arc<UploadTask>>>,
    sink: UploadSink,
    wake: Notify,
    active: AsyncMutex<usize>,
    task_directory: PathBuf,
    persist_lock: AsyncMutex<()>,
    persist_wake: Notify,
}

#[derive(Clone)]
pub struct UploadManager {
    inner: Arc<ManagerInner>,
}

impl UploadManager {
    pub fn new(
        auth: Arc<AuthManager>,
        http: HttpClient,
        sink: UploadSink,
        data_directory: PathBuf,
    ) -> Self {
        let task_directory = data_directory.join(TASKS_DIRECTORY);
        let mut tasks: HashMap<String, Arc<UploadTask>> = HashMap::new();
        // 暂停保持暂停；活动任务标记中断，重试时核对并复用已确认分片。
        for record in load_task_records(&task_directory) {
            if tasks.contains_key(&record.id) {
                continue;
            }
            tasks.insert(record.id.clone(), restore_task(record));
        }
        let manager = Self {
            inner: Arc::new(ManagerInner {
                auth,
                http,
                tasks: RwLock::new(tasks),
                sink,
                wake: Notify::new(),
                active: AsyncMutex::new(0),
                task_directory,
                persist_lock: AsyncMutex::new(()),
                persist_wake: Notify::new(),
            }),
        };
        manager.spawn_scheduler();
        manager.spawn_persister();
        manager
    }

    fn spawn_persister(&self) {
        let inner = self.inner.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                inner.persist_wake.notified().await;
                if let Err(error) = inner.persist().await {
                    // 记录写失败不中断上传；下次状态变更会再次尝试。
                    let _ = error;
                }
            }
        });
    }

    fn schedule_persist(&self) {
        self.inner.persist_wake.notify_one();
    }

    fn spawn_scheduler(&self) {
        let inner = self.inner.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                inner.wake.notified().await;
                while let Some(task) = inner.claim_next_task().await {
                    let view = task.view_async().await;
                    let removed = task.state.lock().await.removed;
                    if !removed {
                        task.emit(&inner.sink, view);
                    }
                    let worker_inner = inner.clone();
                    tauri::async_runtime::spawn(async move {
                        run_upload_task(&worker_inner, task).await;
                    });
                }
            }
        });
    }

    /// 入队上传项；`relative_dir` 非空时先在云端解析/创建目录链
    ///（批内缓存映射，目录创建失败逐项报错），对齐原应用
    /// 「先规划目录、再逐文件上传」的流程。
    pub async fn enqueue_paths(
        &self,
        http: &crate::http::HttpClient,
        access_token: &str,
        target_folder_id: &str,
        items: Vec<UploadItem>,
    ) -> Result<Vec<UploadEnqueueOutcome>, CoreError> {
        let folder_id = normalize_folder_id(target_folder_id)?;
        if items.is_empty() {
            return Err(CoreError::INVALID_QUERY);
        }
        if items.len() > MAX_UPLOAD_BATCH {
            return Err(CoreError::UPLOAD_BATCH_TOO_LARGE);
        }

        // 相对目录 → 云端目录 ID 的批内缓存；空串映射到目标根。
        let mut resolved: HashMap<String, String> = HashMap::new();
        resolved.insert(String::new(), folder_id.clone());

        // 目录解析会打列表/创建接口，不能占着任务锁。
        let mut planned = Vec::with_capacity(items.len());
        for item in items {
            let folder = ensure_relative_dir(
                http,
                access_token,
                &folder_id,
                &item.relative_dir,
                &mut resolved,
            )
            .await;
            planned.push((item, folder));
        }

        let mut outcomes = Vec::with_capacity(planned.len());
        let mut inserted = Vec::new();
        {
            let mut tasks = self.inner.tasks.write().await;
            for (item, folder) in planned {
                let outcome = match folder {
                    Ok(folder) => {
                        let conflict = tasks.values().any(|task| {
                            !task.is_state_terminal()
                                && task.conflicts_with(&item.local_path, &folder)
                        });
                        if conflict {
                            UploadEnqueueOutcome {
                                path: item.local_path.clone(),
                                task: None,
                                error: Some(CoreError::UPLOAD_TASK_CONFLICT),
                            }
                        } else {
                            match prepare_local_file(&item.local_path, &folder, &item.relative_path)
                            {
                                Ok(task) => {
                                    let view = task.view();
                                    tasks.insert(task.id.clone(), task.clone());
                                    inserted.push(task);
                                    UploadEnqueueOutcome {
                                        path: item.local_path.clone(),
                                        task: Some(view),
                                        error: None,
                                    }
                                }
                                Err(error) => UploadEnqueueOutcome {
                                    path: item.local_path.clone(),
                                    task: None,
                                    error: Some(error),
                                },
                            }
                        }
                    }
                    Err(error) => UploadEnqueueOutcome {
                        path: item.local_path.clone(),
                        task: None,
                        error: Some(error),
                    },
                };
                outcomes.push(outcome);
            }
        }
        for task in &inserted {
            task.emit(&self.inner.sink, task.view_async().await);
        }
        if !inserted.is_empty() {
            self.inner.wake.notify_one();
            self.schedule_persist();
        }
        Ok(outcomes)
    }

    pub async fn snapshot(&self) -> Vec<UploadTaskView> {
        let tasks = self.inner.tasks.read().await;
        let mut views = Vec::with_capacity(tasks.len());
        for task in tasks.values() {
            views.push(task.view_async().await);
        }
        views.sort_by(|a, b| (a.created_at, a.id.as_str()).cmp(&(b.created_at, b.id.as_str())));
        views
    }

    pub async fn cancel(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        {
            let mut state = task.state.lock().await;
            if !state.status.is_terminal() {
                state.status = UploadStatus::Cancelled;
                state.speed_bps = 0;
                state.last_speed_at = None;
                state.last_speed_bytes = 0;
                state.error = Some(CoreError::UPLOAD_CANCELLED);
                task.stop.send_replace(true);
            }
        }
        let view = task.view_async().await;
        task.emit(&self.inner.sink, view.clone());
        self.inner.wake.notify_one();
        self.schedule_persist();
        Ok(view)
    }

    pub async fn pause(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        {
            let mut state = task.state.lock().await;
            if state.status == UploadStatus::Queued || state.status.is_running() {
                state.status = UploadStatus::Paused;
                state.speed_bps = 0;
                state.last_speed_at = None;
                state.last_speed_bytes = 0;
                state.error = None;
                task.stop.send_replace(true);
            } else if state.status != UploadStatus::Paused {
                return Err(CoreError::UPLOAD_STATE_INVALID);
            }
        }
        let view = task.view_async().await;
        task.emit(&self.inner.sink, view.clone());
        self.inner.persist().await?;
        Ok(view)
    }

    pub async fn resume(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        {
            let mut state = task.state.lock().await;
            if state.status != UploadStatus::Paused {
                return Err(CoreError::UPLOAD_STATE_INVALID);
            }
            // 不清除 stop：旧 worker 可能尚在退出，调度器会等待它释放所有权。
            state.status = UploadStatus::Queued;
            state.error = None;
        }
        let view = task.view_async().await;
        task.emit(&self.inner.sink, view.clone());
        self.inner.wake.notify_one();
        self.schedule_persist();
        Ok(view)
    }

    pub async fn retry(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        {
            let mut state = task.state.lock().await;
            if !matches!(state.status, UploadStatus::Failed | UploadStatus::Cancelled) {
                return Err(CoreError::UPLOAD_BUSY);
            }
            state.status = UploadStatus::Queued;
            state.bytes_done = 0;
            state.speed_bps = 0;
            state.last_speed_at = None;
            state.last_speed_bytes = 0;
            state.instant = false;
            state.error = None;
        }
        let view = task.view_async().await;
        task.emit(&self.inner.sink, view.clone());
        self.inner.wake.notify_one();
        self.schedule_persist();
        Ok(view)
    }

    pub async fn remove_tasks(&self, task_ids: &[String]) -> Result<Vec<String>, CoreError> {
        if task_ids.is_empty() {
            return Ok(Vec::new());
        }
        let removed = {
            let mut tasks = self.inner.tasks.write().await;
            let mut removed = Vec::new();
            for id in task_ids {
                if let Some(task) = tasks.remove(id) {
                    removed.push(task);
                }
            }
            removed
        };
        let mut removed_ids = Vec::with_capacity(removed.len());
        for task in &removed {
            removed_ids.push(task.id.clone());
            let mut state = task.state.lock().await;
            state.removed = true;
            if !state.status.is_terminal() {
                state.status = UploadStatus::Cancelled;
                state.speed_bps = 0;
                state.error = Some(CoreError::UPLOAD_CANCELLED);
                task.stop.send_replace(true);
            }
        }
        if !removed_ids.is_empty() {
            self.inner.wake.notify_one();
            self.inner.persist().await?;
        }
        Ok(removed_ids)
    }

    pub async fn clear_completed(&self) -> Result<Vec<String>, CoreError> {
        let tasks: Vec<Arc<UploadTask>> = self.inner.tasks.read().await.values().cloned().collect();
        let mut removed_ids = Vec::new();
        for task in tasks {
            if task.state.lock().await.status == UploadStatus::Completed {
                removed_ids.push(task.id.clone());
            }
        }
        if removed_ids.is_empty() {
            return Ok(removed_ids);
        }
        {
            let mut tasks = self.inner.tasks.write().await;
            for id in &removed_ids {
                tasks.remove(id);
            }
        }
        self.inner.persist().await?;
        Ok(removed_ids)
    }

    pub async fn pause_all(&self) -> Result<Vec<UploadTaskView>, CoreError> {
        let mut tasks: Vec<Arc<UploadTask>> =
            self.inner.tasks.read().await.values().cloned().collect();
        tasks.sort_by_key(|task| task.created_at);
        let mut views = Vec::new();
        for task in tasks {
            let paused = {
                let mut state = task.state.lock().await;
                if state.status == UploadStatus::Queued || state.status.is_running() {
                    state.status = UploadStatus::Paused;
                    state.speed_bps = 0;
                    state.last_speed_at = None;
                    state.last_speed_bytes = 0;
                    state.error = None;
                    task.stop.send_replace(true);
                    true
                } else {
                    false
                }
            };
            if paused {
                let view = task.view_async().await;
                task.emit(&self.inner.sink, view.clone());
                views.push(view);
            }
        }
        if !views.is_empty() {
            self.inner.persist().await?;
        }
        Ok(views)
    }

    pub async fn start_all(&self) -> Result<Vec<UploadTaskView>, CoreError> {
        let mut tasks: Vec<Arc<UploadTask>> =
            self.inner.tasks.read().await.values().cloned().collect();
        tasks.sort_by_key(|task| task.created_at);
        let mut views = Vec::new();
        for task in tasks {
            let started = {
                let mut state = task.state.lock().await;
                if matches!(
                    state.status,
                    UploadStatus::Paused | UploadStatus::Failed | UploadStatus::Cancelled
                ) {
                    if matches!(state.status, UploadStatus::Failed | UploadStatus::Cancelled) {
                        state.bytes_done = 0;
                        state.instant = false;
                    }
                    state.status = UploadStatus::Queued;
                    state.speed_bps = 0;
                    state.last_speed_at = None;
                    state.last_speed_bytes = 0;
                    state.error = None;
                    true
                } else {
                    false
                }
            };
            if started {
                let view = task.view_async().await;
                task.emit(&self.inner.sink, view.clone());
                views.push(view);
            }
        }
        if !views.is_empty() {
            self.inner.wake.notify_one();
            self.schedule_persist();
        }
        Ok(views)
    }

    async fn get_task(&self, task_id: &str) -> Result<Arc<UploadTask>, CoreError> {
        let tasks = self.inner.tasks.read().await;
        tasks
            .get(task_id)
            .cloned()
            .ok_or(CoreError::UPLOAD_TASK_UNKNOWN)
    }
}

/// 将拖放路径展开为结构化上传计划：文件带相对目录、目录按深度排序。
/// 跳过符号链接与隐藏文件（`.` 开头，对齐 115-Desktop FolderUploadPlanner）；
/// 单次最多 [`MAX_UPLOAD_BATCH`] 个文件，超出 `truncated=true`。
/// 目录根以自身名称作前缀，使云端保留顶层文件夹；多个目录根也因此不会撞名。
pub fn expand_local_paths(raw_paths: Vec<String>) -> Result<ExpandLocalPathsResult, CoreError> {
    if raw_paths.is_empty() {
        return Err(CoreError::INVALID_QUERY);
    }
    let roots: Vec<(PathBuf, String)> = raw_paths
        .iter()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.contains('\0') {
                return None;
            }
            let path = PathBuf::from(trimmed);
            let display_root = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            Some((path, display_root))
        })
        .collect();
    if roots.is_empty() {
        return Ok(ExpandLocalPathsResult {
            files: Vec::new(),
            folders: Vec::new(),
            truncated: false,
            scanned_dirs: 0,
            skipped: raw_paths.len() as u32,
        });
    }
    let mut files = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let mut seen_folders = std::collections::HashSet::new();
    let mut truncated = false;
    let mut scanned_dirs = 0u32;
    let mut skipped = 0u32;

    for (root, display_root) in &roots {
        // 目录根保留自身名称；单文件直接落在目标目录。
        let prefix = if root.is_dir() {
            display_root.clone()
        } else {
            String::new()
        };
        // 栈条目为 (路径, 自身完整相对路径, 深度)；根的相对路径即 prefix（可空）。
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.clone(), prefix.clone(), 0)];
        while let Some((path, own_relative, depth)) = stack.pop() {
            if files.len() >= MAX_UPLOAD_BATCH {
                truncated = true;
                stack.clear();
                break;
            }
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                skipped += 1;
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            if depth > 0 && name.starts_with('.') {
                skipped += 1;
                continue;
            }
            if meta.is_file() {
                // 文件自身相对路径去掉末段即所在目录。
                let relative_dir = match own_relative.rsplit_once('/') {
                    Some((parent, _)) => parent.to_owned(),
                    None => String::new(),
                };
                files.push(ExpandedFile {
                    path: path.to_string_lossy().into_owned(),
                    relative_path: if own_relative.is_empty() {
                        name
                    } else {
                        own_relative
                    },
                    relative_dir,
                });
                continue;
            }
            if !meta.is_dir() {
                skipped += 1;
                continue;
            }
            if depth >= MAX_UPLOAD_EXPAND_DEPTH {
                truncated = true;
                skipped += 1;
                continue;
            }
            if scanned_dirs as usize >= MAX_UPLOAD_EXPAND_DIRS {
                truncated = true;
                stack.clear();
                break;
            }
            scanned_dirs += 1;
            if !own_relative.is_empty() && seen_folders.insert(own_relative.clone()) {
                folders.push(own_relative.clone());
            }
            let entries = match std::fs::read_dir(&path) {
                Ok(entries) => entries,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let mut children = Vec::new();
            for entry in entries {
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                let child_name = entry.file_name().to_string_lossy().into_owned();
                let child_relative = if own_relative.is_empty() {
                    child_name
                } else {
                    format!("{own_relative}/{child_name}")
                };
                children.push((entry.path(), child_relative));
            }
            // 稳定一点的展开顺序，便于测试与排错。
            children.sort();
            for (child_path, child_relative) in children.into_iter().rev() {
                stack.push((child_path, child_relative, depth + 1));
            }
        }
    }

    // 父目录在前，保证云端创建顺序。
    folders.sort();

    Ok(ExpandLocalPathsResult {
        files,
        folders,
        truncated,
        scanned_dirs,
        skipped,
    })
}

/// 解析（必要时创建）相对目录链，返回云端目录 ID。
/// `resolved` 缓存批内映射；`relative_dir` 为空直接返回目标根。
async fn ensure_relative_dir(
    http: &crate::http::HttpClient,
    access_token: &str,
    root_folder_id: &str,
    relative_dir: &str,
    resolved: &mut HashMap<String, String>,
) -> Result<String, CoreError> {
    if let Some(cached) = resolved.get(relative_dir) {
        return Ok(cached.clone());
    }
    let components = split_relative_dir(relative_dir)?;
    let mut current = root_folder_id.to_owned();
    let mut walked = String::new();
    for component in components {
        walked = if walked.is_empty() {
            component.to_owned()
        } else {
            format!("{walked}/{component}")
        };
        if let Some(cached) = resolved.get(&walked) {
            current = cached.clone();
            continue;
        }
        current = ensure_subfolder(http, access_token, &current, component).await?;
        resolved.insert(walked.clone(), current.clone());
    }
    resolved.insert(relative_dir.to_owned(), current.clone());
    Ok(current)
}

/// 拆分并校验相对目录：拒绝空段、`.`/`..`、反斜杠与超长路径。
fn split_relative_dir(relative_dir: &str) -> Result<Vec<&str>, CoreError> {
    if relative_dir.is_empty() {
        return Ok(Vec::new());
    }
    if relative_dir.contains('\\') || relative_dir.contains('\0') || relative_dir.len() > 1024 {
        return Err(CoreError::INVALID_TARGET);
    }
    let components: Vec<&str> = relative_dir.split('/').collect();
    if components.is_empty()
        || components
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return Err(CoreError::INVALID_TARGET);
    }
    Ok(components)
}

/// 在父目录下找同名子目录；找不到才创建（防重复拖放产生重名目录）。
/// 目录查找按页扫描父目录列表，最多 [`MAX_FOLDER_LOOKUP_PAGES`] 页。
async fn ensure_subfolder(
    http: &crate::http::HttpClient,
    access_token: &str,
    parent_id: &str,
    name: &str,
) -> Result<String, CoreError> {
    let mut offset = 0u64;
    for _ in 0..MAX_FOLDER_LOOKUP_PAGES {
        let query = crate::files::FilesQuery {
            folder_id: parent_id.to_owned(),
            offset,
            limit: 200,
            order: crate::files::FileOrder::FileName,
            ascending: true,
            filter: crate::files::FileFilter::All,
        };
        let page = crate::files::list_files(http, access_token, &query).await?;
        for entry in &page.files {
            if entry.is_directory && entry.name == name {
                return Ok(entry.id.clone());
            }
        }
        if !page.has_more {
            break;
        }
        offset += page.files.len() as u64;
    }
    let created = crate::files::create_folder(http, access_token, parent_id, name).await?;
    Ok(created.id)
}

const MAX_FOLDER_LOOKUP_PAGES: u32 = 3;

impl UploadTask {
    async fn record(&self) -> TaskRecord {
        // 暂停与分片完成可能同时触发落盘，不能因短暂锁竞争写入空的续传态。
        let state = self.state.lock().await;
        TaskRecord {
            id: self.id.clone(),
            file_name: self.file_name.clone(),
            relative_path: self.relative_path.clone(),
            local_path: self.local_path.to_string_lossy().into_owned(),
            target_folder_id: self.target_folder_id.clone(),
            bytes_total: self.bytes_total,
            status: state.status,
            error_code: state.error.map(|error| error.code.to_owned()),
            created_at: self.created_at,
            upload_id: state.upload_id.clone(),
            uploaded_parts: state.uploaded_parts.clone(),
            part_size: state.part_size,
            source_mtime_ns: state.source_mtime_ns,
        }
    }
}

fn restore_task(record: TaskRecord) -> Arc<UploadTask> {
    // 暂停不自动开工；中断任务重试时仍保留分片，重新获取上传上下文。
    let interrupted = !record.status.is_terminal() && record.status != UploadStatus::Paused;
    let status = if interrupted {
        UploadStatus::Failed
    } else {
        record.status
    };
    Arc::new(UploadTask {
        id: record.id,
        file_name: record.file_name,
        relative_path: record.relative_path,
        local_path: PathBuf::from(&record.local_path),
        target_folder_id: record.target_folder_id,
        bytes_total: record.bytes_total,
        state: AsyncMutex::new(UploadTaskState {
            status,
            worker_running: false,
            bytes_done: if status == UploadStatus::Completed {
                record.bytes_total
            } else {
                record.part_size.map_or(0, |part_size| {
                    uploaded_bytes_from_parts(
                        &record
                            .uploaded_parts
                            .iter()
                            .map(|part| part.number)
                            .collect::<Vec<_>>(),
                        part_size,
                        record.bytes_total,
                    )
                })
            },
            speed_bps: 0,
            last_speed_at: None,
            last_speed_bytes: 0,
            instant: false,
            error: interrupted.then_some(CoreError::UPLOAD_INTERRUPTED),
            removed: false,
            pick_code: None,
            file_sha1: None,
            upload_id: record.upload_id,
            uploaded_parts: record.uploaded_parts,
            part_size: record.part_size,
            source_mtime_ns: record.source_mtime_ns,
        }),
        stop: watch::channel(status == UploadStatus::Paused).0,
        created_at: record.created_at,
    })
}

fn load_task_records(directory: &Path) -> Vec<TaskRecord> {
    if ensure_private_directory(directory).is_err() {
        return Vec::new();
    }
    let path = directory.join(TASKS_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    match serde_json::from_slice::<TaskFile>(&bytes) {
        Ok(file) if file.version == TASKS_VERSION => file.tasks,
        _ => {
            // 历史记录损坏时保留原文件，避免下次写入静默覆盖证据。
            let _ = std::fs::rename(
                &path,
                directory.join(format!("tasks.corrupt-{}.json", now_ms())),
            );
            Vec::new()
        }
    }
}

fn prune_task_records(records: &mut Vec<TaskRecord>) {
    if records.len() <= MAX_TASK_RECORDS {
        return;
    }
    let mut remaining = records.len();
    records.retain(|record| {
        if remaining > MAX_TASK_RECORDS && record.status.is_terminal() {
            remaining -= 1;
            false
        } else {
            true
        }
    });
}

impl ManagerInner {
    async fn claim_next_task(&self) -> Option<Arc<UploadTask>> {
        // 先检查并占用容量，再改变任务状态，避免满载时遗留无 worker 的 Hashing。
        let mut active = self.active.lock().await;
        if *active >= MAX_CONCURRENT_UPLOADS {
            return None;
        }
        let tasks = self.tasks.read().await;
        for task in tasks.values() {
            let mut state = task.state.lock().await;
            if state.status == UploadStatus::Queued && !state.worker_running {
                state.status = UploadStatus::Hashing;
                state.worker_running = true;
                task.stop.send_replace(false);
                *active += 1;
                return Some(task.clone());
            }
        }
        None
    }

    async fn finish_worker(&self, task: &UploadTask) {
        task.state.lock().await.worker_running = false;
        {
            let mut active = self.active.lock().await;
            *active = active.saturating_sub(1);
        }
        self.persist_wake.notify_one();
        self.wake.notify_one();
    }

    /// 记录文件只含恢复所需的本地元数据；串行写入避免并发改同一临时文件。
    async fn persist(&self) -> Result<(), CoreError> {
        let _guard = self.persist_lock.lock().await;
        let mut records: Vec<TaskRecord> = {
            let tasks = self.tasks.read().await;
            let mut records = Vec::with_capacity(tasks.len());
            for task in tasks.values() {
                records.push(task.record().await);
            }
            records
        };
        records.sort_by_key(|record| record.created_at);
        prune_task_records(&mut records);
        write_json_atomic(
            &self.task_directory,
            TASKS_FILE,
            TASKS_TEMP_FILE,
            &TaskFile {
                version: TASKS_VERSION,
                tasks: records,
            },
        )
    }
}

#[cfg(unix)]
fn mtime_of(metadata: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    metadata
        .mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(metadata.mtime_nsec())
}

#[cfg(not(unix))]
fn mtime_of(_metadata: &std::fs::Metadata) -> i64 {
    0
}

fn prepare_local_file(
    raw_path: &str,
    folder_id: &str,
    relative_path: &str,
) -> Result<Arc<UploadTask>, CoreError> {
    let path = PathBuf::from(raw_path);
    if raw_path.trim().is_empty() || raw_path.contains('\0') {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let meta = std::fs::metadata(&path).map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    if !meta.is_file() {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or(CoreError::INVALID_NAME)?
        .to_owned();
    if file_name.len() > 255 {
        return Err(CoreError::INVALID_NAME);
    }
    Ok(Arc::new(UploadTask {
        id: Uuid::new_v4().to_string(),
        file_name,
        relative_path: relative_path.to_owned(),
        local_path: path,
        target_folder_id: folder_id.to_owned(),
        bytes_total: meta.len(),
        state: AsyncMutex::new(UploadTaskState {
            status: UploadStatus::Queued,
            worker_running: false,
            bytes_done: 0,
            speed_bps: 0,
            last_speed_at: None,
            last_speed_bytes: 0,
            instant: false,
            error: None,
            removed: false,
            pick_code: None,
            file_sha1: None,
            upload_id: None,
            uploaded_parts: Vec::new(),
            part_size: None,
            source_mtime_ns: Some(mtime_of(&meta)),
        }),
        stop: watch::channel(false).0,
        created_at: now_ms(),
    }))
}

fn normalize_folder_id(value: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok("0".to_owned());
    }
    if !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CoreError::INVALID_TARGET);
    }
    Ok(trimmed.to_owned())
}

fn target_param(folder_id: &str) -> String {
    format!("U_1_{folder_id}")
}

async fn run_upload_task(inner: &ManagerInner, task: Arc<UploadTask>) {
    inner.persist_wake.notify_one();
    let result = task
        .run_until_stopped(async {
            let access_token = inner.auth.access_token().await?;
            let result = upload_one(inner, &access_token, &task).await;
            if result == Err(CoreError::AUTH_EXPIRED) {
                inner.auth.invalidate_token(&access_token)?;
            }
            result
        })
        .await;
    if let Err(error) = result
        && !task.is_stopped()
    {
        task.set_failed(&inner.sink, error).await;
    }
    inner.finish_worker(&task).await;
}

async fn wait_for_upload_stop(mut stop: watch::Receiver<bool>) {
    while !*stop.borrow_and_update() {
        if stop.changed().await.is_err() {
            break;
        }
    }
}

async fn upload_one(
    inner: &ManagerInner,
    access_token: &str,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    task.set_status(&inner.sink, UploadStatus::Hashing).await;
    ensure_running(task)?;
    task.prepare_source().await?;

    let (file_sha1, pre_sha1) = hash_local_file(&task.local_path, task.bytes_total, task).await?;
    {
        let mut state = task.state.lock().await;
        state.file_sha1 = Some(file_sha1.clone());
    }

    let mut init = upload_init(
        &inner.http,
        access_token,
        &UploadInitParams {
            file_name: &task.file_name,
            file_size: task.bytes_total,
            target_folder_id: &task.target_folder_id,
            file_sha1: &file_sha1,
            pre_sha1: &pre_sha1,
            pick_code: None,
            sign_key: None,
            sign_val: None,
        },
    )
    .await?;

    if matches!(init.status, 6..=8) {
        let sign_check = init.sign_check.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_key = init.sign_key.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_val = hash_sign_range(&task.local_path, &sign_check).await?;
        init = upload_init(
            &inner.http,
            access_token,
            &UploadInitParams {
                file_name: &task.file_name,
                file_size: task.bytes_total,
                target_folder_id: &task.target_folder_id,
                file_sha1: &file_sha1,
                pre_sha1: &pre_sha1,
                pick_code: None,
                sign_key: Some(&sign_key),
                sign_val: Some(&sign_val),
            },
        )
        .await?;
    }

    if init.status == 2 {
        task.set_completed(&inner.sink, true).await;
        return Ok(());
    }

    // status==1 或其他需实际上传：需要 bucket/object/callback。
    let session = match oss_session_from_init(&init) {
        Ok(session) => session,
        Err(_) => {
            // 重试路径：若任务已有 pick_code，走 resume。
            let pick_code = {
                let state = task.state.lock().await;
                state.pick_code.clone()
            };
            if let Some(pick_code) = pick_code {
                let resumed = upload_resume(
                    &inner.http,
                    access_token,
                    task.bytes_total,
                    &task.target_folder_id,
                    &file_sha1,
                    &pick_code,
                )
                .await?;
                oss_session_from_resume(&resumed)?
            } else {
                return Err(CoreError::INVALID_RESPONSE);
            }
        }
    };

    if let Some(pick_code) = init.pick_code.clone() {
        let mut state = task.state.lock().await;
        state.pick_code = Some(pick_code);
    }

    task.set_status(&inner.sink, UploadStatus::Uploading).await;
    ensure_running(task)?;

    let token = upload_get_token(&inner.http, access_token).await?;

    // 分片续传：任务带未完成会话且文件未变化时，先尝试续传。
    let resume_state = {
        let state = task.state.lock().await;
        match (&state.upload_id, state.part_size) {
            (Some(upload_id), Some(part_size)) if part_size > 0 => {
                Some((upload_id.clone(), part_size, state.uploaded_parts.clone()))
            }
            _ => None,
        }
    };
    if let Some((upload_id, part_size, local_parts)) = resume_state {
        match try_resume_multipart(
            inner,
            &token,
            &session,
            task,
            &upload_id,
            part_size,
            &local_parts,
        )
        .await
        {
            Ok(ResumeOutcome::Completed) => {
                task.set_completed(&inner.sink, false).await;
                return Ok(());
            }
            Ok(ResumeOutcome::SessionGone) => {
                // OSS 会话已失效：丢弃续传态，走全新上传。
                let mut state = task.state.lock().await;
                state.upload_id = None;
                state.uploaded_parts.clear();
                state.part_size = None;
            }
            Err(error) => return Err(error),
        }
    }

    oss_upload_file(inner, &token, &session, task).await?;
    task.set_completed(&inner.sink, false).await;
    Ok(())
}

fn ensure_running(task: &UploadTask) -> Result<(), CoreError> {
    if task.is_stopped() {
        Err(CoreError::UPLOAD_CANCELLED)
    } else {
        Ok(())
    }
}

async fn hash_local_file(
    path: &Path,
    total: u64,
    task: &UploadTask,
) -> Result<(String, String), CoreError> {
    let mut file = File::open(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut full = Sha1::new();
    let mut pre = Sha1::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut read_total = 0u64;

    loop {
        ensure_running(task)?;
        let n = file
            .read(&mut buf)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        if n == 0 {
            break;
        }
        full.update(&buf[..n]);
        let pre_remain = PRE_HASH_BYTES.saturating_sub(read_total);
        if pre_remain > 0 {
            let take = (n as u64).min(pre_remain) as usize;
            pre.update(&buf[..take]);
        }
        read_total += n as u64;
    }
    if read_total != total {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    Ok((
        hex_upper(full.finalize().as_slice()),
        hex_upper(pre.finalize().as_slice()),
    ))
}

async fn hash_sign_range(path: &Path, sign_check: &str) -> Result<String, CoreError> {
    let (start, end) = parse_sign_check(sign_check)?;
    if end < start {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let len = end - start + 1;
    if len > 16 * 1024 * 1024 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let mut file = File::open(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    file.seek(SeekFrom::Start(start))
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    let mut hasher = Sha1::new();
    let mut remaining = len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = file
            .read(&mut buf[..want])
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        if n == 0 {
            return Err(CoreError::LOCAL_FILE);
        }
        hasher.update(&buf[..n]);
        remaining -= n as u64;
    }
    Ok(hex_upper(hasher.finalize().as_slice()))
}

/// 解析服务端二次认证的 `sign_check` 区间（"start-end"）。
/// rename 等写操作复用同一格式（见 docs/archive/analysis/write-ops.md）。
pub(crate) fn parse_sign_check(value: &str) -> Result<(u64, u64), CoreError> {
    let mut parts = value.split('-');
    let start = parts
        .next()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .parse::<u64>()
        .map_err(|_| CoreError::INVALID_RESPONSE)?;
    let end = parts
        .next()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .parse::<u64>()
        .map_err(|_| CoreError::INVALID_RESPONSE)?;
    if parts.next().is_some() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok((start, end))
}

pub(crate) fn hex_upper(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

/// 将本地文件上传（或秒传）到目标目录，返回 BT 离线所需的 pick_code + SHA-1。
/// 仅用于小文件（如 `.torrent`）；不进入上传任务队列，不向展示层回传凭证。
#[derive(Debug, Clone)]
pub struct StagedCloudFile {
    pub pick_code: String,
    pub sha1_hex: String,
}

const MAX_STAGE_BYTES: u64 = 32 * 1024 * 1024;

pub async fn stage_local_file(
    http: &HttpClient,
    access_token: &str,
    local_path: &Path,
    target_folder_id: &str,
) -> Result<StagedCloudFile, CoreError> {
    let folder_id = normalize_folder_id(target_folder_id)?;
    let meta = std::fs::metadata(local_path).map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    if !meta.is_file() {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let file_size = meta.len();
    if file_size == 0 || file_size > MAX_STAGE_BYTES {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let file_name = local_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or(CoreError::INVALID_NAME)?;
    if file_name.len() > 255 {
        return Err(CoreError::INVALID_NAME);
    }

    let (file_sha1, pre_sha1) = hash_local_file_plain(local_path, file_size).await?;
    let mut init = upload_init(
        http,
        access_token,
        &UploadInitParams {
            file_name,
            file_size,
            target_folder_id: &folder_id,
            file_sha1: &file_sha1,
            pre_sha1: &pre_sha1,
            pick_code: None,
            sign_key: None,
            sign_val: None,
        },
    )
    .await?;

    if matches!(init.status, 6..=8) {
        let sign_check = init.sign_check.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_key = init.sign_key.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_val = hash_sign_range(local_path, &sign_check).await?;
        init = upload_init(
            http,
            access_token,
            &UploadInitParams {
                file_name,
                file_size,
                target_folder_id: &folder_id,
                file_sha1: &file_sha1,
                pre_sha1: &pre_sha1,
                pick_code: None,
                sign_key: Some(&sign_key),
                sign_val: Some(&sign_val),
            },
        )
        .await?;
    }

    if init.status == 2 {
        let file_id = init.file_id.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let source = crate::files::get_download_source(http, access_token, &file_id).await?;
        return Ok(StagedCloudFile {
            pick_code: source.pick_code,
            sha1_hex: hex_upper(&source.sha1),
        });
    }

    let pick_code = init
        .pick_code
        .clone()
        .filter(|value| !value.is_empty())
        .ok_or(CoreError::INVALID_RESPONSE)?;
    let session = oss_session_from_init(&init)?;
    let token = upload_get_token(http, access_token).await?;
    let callback_pick_code =
        oss_put_object_plain(http, &token, &session, local_path, file_size).await?;
    Ok(StagedCloudFile {
        // 回调数据中的 pick_code 是 115 落库后的权威值；缺失时回退 init 返回值。
        pick_code: callback_pick_code.unwrap_or(pick_code),
        sha1_hex: file_sha1,
    })
}

async fn hash_local_file_plain(path: &Path, total: u64) -> Result<(String, String), CoreError> {
    let mut file = File::open(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut full = Sha1::new();
    let mut pre = Sha1::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut read_total = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        if n == 0 {
            break;
        }
        full.update(&buf[..n]);
        let pre_remain = PRE_HASH_BYTES.saturating_sub(read_total);
        if pre_remain > 0 {
            let take = (n as u64).min(pre_remain) as usize;
            pre.update(&buf[..take]);
        }
        read_total += n as u64;
    }
    if read_total != total {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    Ok((
        hex_upper(full.finalize().as_slice()),
        hex_upper(pre.finalize().as_slice()),
    ))
}

/// 校验携带回调头的 OSS 请求结果：OSS 在回调失败时返回 203（非 200），
/// 成功时响应体为 115 回调结果 `{"state":…,"data":{"pick_code":…}}`。
/// 原应用同样解析该响应并在回调失败时报错（docs/archive/analysis/upload.md 证据 #8）。
/// 返回回调数据中的 pick_code（可能缺省）。
async fn verify_callback_response(
    response: reqwest::Response,
) -> Result<Option<String>, CoreError> {
    if response.status().as_u16() != 200 {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let body = response.text().await.map_err(|_| CoreError::NETWORK)?;
    parse_callback_body(&body)
}

fn parse_callback_body(body: &str) -> Result<Option<String>, CoreError> {
    let value: Value =
        serde_json::from_str(body.trim()).map_err(|_| CoreError::INVALID_RESPONSE)?;
    let object = json::object(&value)?;
    let state_ok = match object.get("state") {
        Some(Value::Bool(passed)) => *passed,
        Some(Value::Number(number)) => number.as_i64().unwrap_or(1) != 0,
        _ => false,
    };
    if !state_ok {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let data = object.get("data").ok_or(CoreError::INVALID_RESPONSE)?;
    let data = json::object(data)?;
    match data.get("pick_code") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

async fn oss_put_object_plain(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    local_path: &Path,
    file_size: u64,
) -> Result<Option<String>, CoreError> {
    let host = oss_host(token, &session.bucket)?;
    let url = format!("https://{host}/{}", session.object);
    let date = gmt_now();
    let callback_b64 = b64(&session.callback);
    let callback_var_b64 = b64(&session.callback_var);
    let canonical_headers = format!(
        "x-oss-callback:{callback_b64}\nx-oss-callback-var:{callback_var_b64}\nx-oss-security-token:{}\n",
        token.security_token
    );
    let resource = format!("/{}/{}", session.bucket, session.object);
    let signature = oss_sign(
        &token.access_key_secret,
        "PUT",
        "",
        "application/octet-stream",
        &date,
        &canonical_headers,
        &resource,
    )?;
    let authorization = format!("OSS {}:{}", token.access_key_id, signature);

    let mut file = File::open(local_path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut body = Vec::with_capacity(file_size as usize);
    file.read_to_end(&mut body)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    if body.len() as u64 != file_size {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }

    let response = http
        .raw_client()
        .put(&url)
        .header("Date", &date)
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", authorization)
        .header("x-oss-security-token", &token.security_token)
        .header("x-oss-callback", &callback_b64)
        .header("x-oss-callback-var", &callback_var_b64)
        .timeout(OSS_REQUEST_TIMEOUT)
        .body(body)
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;

    verify_callback_response(response).await
}

struct UploadInitParams<'a> {
    file_name: &'a str,
    file_size: u64,
    target_folder_id: &'a str,
    file_sha1: &'a str,
    pre_sha1: &'a str,
    pick_code: Option<&'a str>,
    sign_key: Option<&'a str>,
    sign_val: Option<&'a str>,
}

#[derive(Debug, Clone)]
struct UploadInitResult {
    status: i64,
    pick_code: Option<String>,
    file_id: Option<String>,
    sign_key: Option<String>,
    sign_check: Option<String>,
    bucket: Option<String>,
    object: Option<String>,
    callback: Option<String>,
    callback_var: Option<String>,
}

#[derive(Debug, Clone)]
struct UploadResumeResult {
    bucket: Option<String>,
    object: Option<String>,
    callback: Option<String>,
    callback_var: Option<String>,
}

#[derive(Debug, Clone)]
struct OssToken {
    endpoint: String,
    access_key_id: String,
    access_key_secret: String,
    security_token: String,
}

#[derive(Debug, Clone)]
struct OssSession {
    bucket: String,
    object: String,
    callback: String,
    callback_var: String,
}

async fn upload_init(
    http: &HttpClient,
    access_token: &str,
    params: &UploadInitParams<'_>,
) -> Result<UploadInitResult, CoreError> {
    let size = params.file_size.to_string();
    let target = target_param(params.target_folder_id);
    let mut fields: Vec<(&str, &str)> = vec![
        ("file_name", params.file_name),
        ("file_size", size.as_str()),
        ("target", target.as_str()),
        ("fileid", params.file_sha1),
        ("preid", params.pre_sha1),
    ];
    if let Some(pick_code) = params.pick_code
        && !pick_code.is_empty()
    {
        fields.push(("pick_code", pick_code));
    }
    if let (Some(sign_key), Some(sign_val)) = (params.sign_key, params.sign_val) {
        fields.push(("sign_key", sign_key));
        fields.push(("sign_val", sign_val));
    }
    let response = http
        .post_form_authorized(UPLOAD_INIT_URL, &fields, access_token)
        .await?;
    parse_upload_init(&response)
}

async fn upload_get_token(http: &HttpClient, access_token: &str) -> Result<OssToken, CoreError> {
    let response = http
        .get_authorized(UPLOAD_GET_TOKEN_URL, &[], access_token)
        .await?;
    parse_upload_token(&response)
}

async fn upload_resume(
    http: &HttpClient,
    access_token: &str,
    file_size: u64,
    target_folder_id: &str,
    file_sha1: &str,
    pick_code: &str,
) -> Result<UploadResumeResult, CoreError> {
    let size = file_size.to_string();
    let target = target_param(target_folder_id);
    let response = http
        .post_form_authorized(
            UPLOAD_RESUME_URL,
            &[
                ("file_size", size.as_str()),
                ("target", target.as_str()),
                ("fileid", file_sha1),
                ("pick_code", pick_code),
            ],
            access_token,
        )
        .await?;
    parse_upload_resume(&response)
}

fn parse_upload_init(value: &Value) -> Result<UploadInitResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let status = json::i64(object.get("status").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let pick_code = optional_nonempty(object.get("pick_code"))?;
    let sign_key = optional_nonempty(object.get("sign_key"))?;
    let sign_check = optional_nonempty(object.get("sign_check"))?;
    let bucket = optional_nonempty(object.get("bucket"))?;
    let object_key = optional_nonempty(object.get("object"))?;
    let (callback, callback_var) = parse_callback(object.get("callback"))?;
    let file_id = optional_nonempty(object.get("file_id"))?;
    Ok(UploadInitResult {
        status,
        pick_code,
        file_id,
        sign_key,
        sign_check,
        bucket,
        object: object_key,
        callback,
        callback_var,
    })
}

fn parse_upload_resume(value: &Value) -> Result<UploadResumeResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    // pick_code is returned by resume but resume flow already holds the active code.
    let _pick_code = optional_nonempty(object.get("pick_code"))?;
    let bucket = optional_nonempty(object.get("bucket"))?;
    let object_key = optional_nonempty(object.get("object"))?;
    let (callback, callback_var) = parse_callback(object.get("callback"))?;
    Ok(UploadResumeResult {
        bucket,
        object: object_key,
        callback,
        callback_var,
    })
}

fn parse_upload_token(value: &Value) -> Result<OssToken, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let endpoint =
        json::string(object.get("endpoint").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let access_key_id = json::string(
        object
            .get("AccessKeyId")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    let access_key_secret = json::string(
        object
            .get("AccessKeySecret")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    let security_token = json::string(
        object
            .get("SecurityToken")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    Ok(OssToken {
        endpoint,
        access_key_id,
        access_key_secret,
        security_token,
    })
}

fn optional_nonempty(value: Option<&Value>) -> Result<Option<String>, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn parse_callback(value: Option<&Value>) -> Result<(Option<String>, Option<String>), CoreError> {
    match value {
        None | Some(Value::Null) => Ok((None, None)),
        Some(Value::Array(items)) => {
            let first = items.first().ok_or(CoreError::INVALID_RESPONSE)?;
            parse_callback_object(first)
        }
        Some(Value::Object(_)) => parse_callback_object(value.unwrap()),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn parse_callback_object(value: &Value) -> Result<(Option<String>, Option<String>), CoreError> {
    let object = json::object(value)?;
    let callback = optional_nonempty(object.get("callback"))?;
    let callback_var = optional_nonempty(object.get("callback_var"))?;
    Ok((callback, callback_var))
}

fn oss_session_from_init(init: &UploadInitResult) -> Result<OssSession, CoreError> {
    Ok(OssSession {
        bucket: init.bucket.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        object: init.object.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback: init.callback.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback_var: init
            .callback_var
            .clone()
            .ok_or(CoreError::INVALID_RESPONSE)?,
    })
}

fn oss_session_from_resume(resume: &UploadResumeResult) -> Result<OssSession, CoreError> {
    Ok(OssSession {
        bucket: resume.bucket.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        object: resume.object.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback: resume.callback.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback_var: resume
            .callback_var
            .clone()
            .ok_or(CoreError::INVALID_RESPONSE)?,
    })
}

fn cal_part_size(file_size: u64) -> u64 {
    let mut part_size = DEFAULT_PART_SIZE;
    if file_size > part_size {
        // 对齐 OpenList 115_open/upload.go 的分片阶梯（避免超过 10000 片）。
        const TB: u64 = 1024 * 1024 * 1024 * 1024;
        const GB: u64 = 1024 * 1024 * 1024;
        if file_size > TB {
            part_size = 5 * GB;
        } else if file_size > 768 * GB {
            part_size = 109_951_163;
        } else if file_size > 512 * GB {
            part_size = 82_463_373;
        } else if file_size > 384 * GB {
            part_size = 54_975_582;
        } else if file_size > 256 * GB {
            part_size = 41_231_687;
        } else if file_size > 128 * GB {
            part_size = 27_487_791;
        }
    }
    part_size
}

async fn oss_upload_file(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    if task.bytes_total <= DEFAULT_PART_SIZE {
        oss_put_object(&inner.http, token, session, task, &inner.sink).await
    } else {
        oss_multipart_upload(inner, token, session, task).await
    }
}

/// 合并本地与远端已传分片：按分片号去重，远端为准（服务端是权威状态），
/// 结果按分片号升序。
fn merge_parts(local: &[UploadPart], remote: &[UploadPart]) -> Vec<UploadPart> {
    let mut merged: Vec<UploadPart> = remote.to_vec();
    for part in local {
        if !merged.iter().any(|existing| existing.number == part.number) {
            merged.push(part.clone());
        }
    }
    merged.sort_by_key(|part| part.number);
    merged
}

/// 已传分片对应的字节数：第 n 片大小 = min(part_size, total - (n-1)*part_size)。
fn uploaded_bytes_from_parts(numbers: &[i32], part_size: u64, total: u64) -> u64 {
    numbers
        .iter()
        .filter(|number| **number >= 1)
        .map(|number| {
            let offset =
                (u64::try_from(*number).unwrap_or(0).saturating_sub(1)).saturating_mul(part_size);
            total.saturating_sub(offset).min(part_size)
        })
        .fold(0u64, u64::saturating_add)
        .min(total)
}

/// 从 OSS ListParts XML 提取分片列表；ETag 去掉包裹引号以与响应头形态一致。
fn parse_list_parts_xml(xml: &str) -> Vec<UploadPart> {
    let mut parts = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<Part>") {
        let Some(end) = rest[start..].find("</Part>") else {
            break;
        };
        let block = &rest[start..start + end];
        let number =
            extract_xml_tag(block, "PartNumber").and_then(|text| text.trim().parse::<i32>().ok());
        let etag =
            extract_xml_tag(block, "ETag").map(|text| text.trim().trim_matches('"').to_owned());
        if let (Some(number), Some(etag)) = (number, etag)
            && !etag.is_empty()
        {
            parts.push(UploadPart { number, etag });
        }
        rest = &rest[start + end + "</Part>".len()..];
    }
    parts
}

/// ListParts 分页是否未完（`<IsTruncated>true</IsTruncated>`）。
fn list_parts_truncated(xml: &str) -> Option<i64> {
    let truncated = extract_xml_tag(xml, "IsTruncated")?;
    truncated.trim().eq_ignore_ascii_case("true").then(|| {
        extract_xml_tag(xml, "NextPartNumberMarker")
            .and_then(|text| text.trim().parse::<i64>().ok())
            .unwrap_or_default()
    })
}

/// 恢复分片的两种结果：完成，或 OSS 会话已失效（回退全新上传）。
enum ResumeOutcome {
    Completed,
    SessionGone,
}

fn oss_host(token: &OssToken, bucket: &str) -> Result<String, CoreError> {
    let endpoint = token.endpoint.trim();
    let without_scheme = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"))
        .unwrap_or(endpoint)
        .trim_end_matches('/');
    if without_scheme.is_empty() || bucket.is_empty() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok(format!("{bucket}.{without_scheme}"))
}

fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
}

fn oss_sign(
    secret: &str,
    method: &str,
    content_md5: &str,
    content_type: &str,
    date: &str,
    canonical_headers: &str,
    canonical_resource: &str,
) -> Result<String, CoreError> {
    let string_to_sign = format!(
        "{method}\n{content_md5}\n{content_type}\n{date}\n{canonical_headers}{canonical_resource}"
    );
    let mut mac =
        HmacSha1::new_from_slice(secret.as_bytes()).map_err(|_| CoreError::INVALID_RESPONSE)?;
    mac.update(string_to_sign.as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}

fn gmt_now() -> String {
    httpdate::fmt_http_date(std::time::SystemTime::now())
}

async fn oss_put_object(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
    sink: &UploadSink,
) -> Result<(), CoreError> {
    ensure_running(task)?;
    let host = oss_host(token, &session.bucket)?;
    let url = format!("https://{host}/{}", session.object);
    let date = gmt_now();
    let callback_b64 = b64(&session.callback);
    let callback_var_b64 = b64(&session.callback_var);
    let canonical_headers = format!(
        "x-oss-callback:{callback_b64}\nx-oss-callback-var:{callback_var_b64}\nx-oss-security-token:{}\n",
        token.security_token
    );
    let resource = format!("/{}/{}", session.bucket, session.object);
    let signature = oss_sign(
        &token.access_key_secret,
        "PUT",
        "",
        "application/octet-stream",
        &date,
        &canonical_headers,
        &resource,
    )?;
    let authorization = format!("OSS {}:{}", token.access_key_id, signature);

    let mut file = File::open(&task.local_path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut body = Vec::with_capacity(task.bytes_total as usize);
    file.read_to_end(&mut body)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    ensure_running(task)?;

    let response = http
        .raw_client()
        .put(&url)
        .header("Date", &date)
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", authorization)
        .header("x-oss-security-token", &token.security_token)
        .header("x-oss-callback", &callback_b64)
        .header("x-oss-callback-var", &callback_var_b64)
        .timeout(OSS_REQUEST_TIMEOUT)
        .body(body)
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;

    verify_callback_response(response).await?;
    task.set_progress(sink, task.bytes_total, UploadStatus::Uploading)
        .await;
    Ok(())
}

/// OSS 分片上传上下文（避免 `upload_selected_parts` 参数过多触发 clippy）。
struct SelectedPartsCtx<'a> {
    inner: &'a ManagerInner,
    token: &'a OssToken,
    session: &'a OssSession,
    task: &'a Arc<UploadTask>,
    host: &'a str,
    upload_id: &'a str,
    part_size: u64,
}

/// 按分片号逐片上传（seek 到分片偏移），每片完成后更新任务续传态并调度落盘。
async fn upload_selected_parts(
    ctx: &SelectedPartsCtx<'_>,
    numbers: &[i32],
    file: &mut File,
) -> Result<Vec<UploadPart>, CoreError> {
    let mut uploaded = Vec::with_capacity(numbers.len());
    for &number in numbers {
        ensure_running(ctx.task)?;
        let offset = (u64::try_from(number).unwrap_or(1).saturating_sub(1)) * ctx.part_size;
        let this_size = (ctx.task.bytes_total - offset).min(ctx.part_size);
        file.seek(SeekFrom::Start(offset))
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let mut buf = vec![0u8; this_size as usize];
        file.read_exact(&mut buf)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let etag = oss_upload_part(
            &ctx.inner.http,
            ctx.token,
            ctx.session,
            ctx.host,
            ctx.upload_id,
            number,
            &buf,
        )
        .await?;
        let part = UploadPart {
            number,
            etag: etag.clone(),
        };
        uploaded.push(part.clone());
        {
            let mut state = ctx.task.state.lock().await;
            state.upload_id = Some(ctx.upload_id.to_owned());
            state.part_size = Some(ctx.part_size);
            if !state
                .uploaded_parts
                .iter()
                .any(|existing| existing.number == number)
            {
                state.uploaded_parts.push(part);
            }
            let done = uploaded_bytes_from_parts(
                &state
                    .uploaded_parts
                    .iter()
                    .map(|p| p.number)
                    .collect::<Vec<_>>(),
                ctx.part_size,
                ctx.task.bytes_total,
            );
            drop(state);
            ctx.task
                .set_progress(
                    &ctx.inner.sink,
                    done.min(ctx.task.bytes_total),
                    UploadStatus::Uploading,
                )
                .await;
        }
        ctx.inner.persist_wake.notify_one();
    }
    Ok(uploaded)
}

async fn oss_multipart_upload(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    let host = oss_host(token, &session.bucket)?;
    let upload_id = oss_initiate_multipart(&inner.http, token, session, &host).await?;
    let part_size = cal_part_size(task.bytes_total);
    {
        let mut state = task.state.lock().await;
        state.upload_id = Some(upload_id.clone());
        state.part_size = Some(part_size);
        state.uploaded_parts.clear();
    }
    let part_count = task.bytes_total.div_ceil(part_size);
    let numbers: Vec<i32> = (1..=i64::try_from(part_count).unwrap_or(1) as i32).collect();
    let mut file = File::open(&task.local_path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let uploaded = upload_selected_parts(
        &SelectedPartsCtx {
            inner,
            token,
            session,
            task,
            host: &host,
            upload_id: &upload_id,
            part_size,
        },
        &numbers,
        &mut file,
    )
    .await?;
    ensure_running(task)?;
    let etags: Vec<(i32, String)> = uploaded
        .into_iter()
        .map(|part| (part.number, part.etag))
        .collect();
    oss_complete_multipart(&inner.http, token, session, &host, &upload_id, &etags).await
}

/// 分片续传：列举远端分片并与本地记录合并，只补缺失分片后 complete。
/// ListParts 失败视为会话失效（返回 SessionGone，调用方回退全新上传）；
/// 补传失败原样返回错误——本 run 新传的分片已入续传态，下次重试继续。
async fn try_resume_multipart(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
    upload_id: &str,
    part_size: u64,
    local_parts: &[UploadPart],
) -> Result<ResumeOutcome, CoreError> {
    let host = oss_host(token, &session.bucket)?;
    let remote_parts = match oss_list_parts(&inner.http, token, session, &host, upload_id).await {
        Ok(parts) => parts,
        Err(_) => return Ok(ResumeOutcome::SessionGone),
    };
    let merged = merge_parts(local_parts, &remote_parts);
    let merged_numbers: Vec<i32> = merged.iter().map(|part| part.number).collect();
    let done = uploaded_bytes_from_parts(&merged_numbers, part_size, task.bytes_total);
    task.set_progress(
        &inner.sink,
        done.min(task.bytes_total),
        UploadStatus::Uploading,
    )
    .await;

    let part_count = task.bytes_total.div_ceil(part_size);
    let missing: Vec<i32> = (1..=i64::try_from(part_count).unwrap_or(1) as i32)
        .filter(|number| !merged_numbers.contains(number))
        .collect();

    // 以 merged 为基准补传；complete 需要全部分片按号升序。
    let mut all_parts = merged;
    if !missing.is_empty() {
        let mut file = File::open(&task.local_path)
            .await
            .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
        let uploaded = upload_selected_parts(
            &SelectedPartsCtx {
                inner,
                token,
                session,
                task,
                host: &host,
                upload_id,
                part_size,
            },
            &missing,
            &mut file,
        )
        .await?;
        // 远端已确认的分片与本 run 新传的合并（新传已入 state，去重合入）。
        for part in uploaded {
            if !all_parts
                .iter()
                .any(|existing| existing.number == part.number)
            {
                all_parts.push(part);
            }
        }
        all_parts.sort_by_key(|part| part.number);
    }
    ensure_running(task)?;
    let etags: Vec<(i32, String)> = all_parts
        .into_iter()
        .map(|part| (part.number, part.etag))
        .collect();
    oss_complete_multipart(&inner.http, token, session, &host, upload_id, &etags).await?;
    Ok(ResumeOutcome::Completed)
}

async fn oss_initiate_multipart(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
) -> Result<String, CoreError> {
    let url = format!("https://{host}/{}?uploads", session.object);
    let date = gmt_now();
    let canonical_headers = format!("x-oss-security-token:{}\n", token.security_token);
    let resource = format!("/{}/{}?uploads", session.bucket, session.object);
    let signature = oss_sign(
        &token.access_key_secret,
        "POST",
        "",
        "",
        &date,
        &canonical_headers,
        &resource,
    )?;
    let authorization = format!("OSS {}:{}", token.access_key_id, signature);
    let response = http
        .raw_client()
        .post(&url)
        .header("Date", &date)
        .header("Authorization", authorization)
        .header("x-oss-security-token", &token.security_token)
        .timeout(OSS_REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;
    if !response.status().is_success() {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let text = response.text().await.map_err(|_| CoreError::NETWORK)?;
    extract_xml_tag(&text, "UploadId").ok_or(CoreError::INVALID_RESPONSE)
}

/// 列举已上传分片（含分页）；任何失败原样返回 Err 由调用方决定回退。
async fn oss_list_parts(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
) -> Result<Vec<UploadPart>, CoreError> {
    let mut parts = Vec::new();
    let mut marker: Option<i64> = None;
    for _ in 0..100 {
        let query = match marker {
            Some(value) => {
                format!("uploadId={upload_id}&part-number-marker={value}&max-parts=1000")
            }
            None => format!("uploadId={upload_id}&max-parts=1000"),
        };
        let url = format!("https://{host}/{}?{query}", session.object);
        let date = gmt_now();
        let canonical_headers = format!("x-oss-security-token:{}\n", token.security_token);
        let resource = format!(
            "/{}/{}?uploadId={upload_id}",
            session.bucket, session.object
        );
        let signature = oss_sign(
            &token.access_key_secret,
            "GET",
            "",
            "",
            &date,
            &canonical_headers,
            &resource,
        )?;
        let authorization = format!("OSS {}:{}", token.access_key_id, signature);
        let response = http
            .raw_client()
            .get(&url)
            .header("Date", &date)
            .header("Authorization", authorization)
            .header("x-oss-security-token", &token.security_token)
            .timeout(OSS_REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(|_| CoreError::NETWORK)?;
        if !response.status().is_success() {
            return Err(CoreError::UPSTREAM_REJECTED);
        }
        let text = response.text().await.map_err(|_| CoreError::NETWORK)?;
        parts.extend(parse_list_parts_xml(&text));
        match list_parts_truncated(&text) {
            Some(next) if next > 0 => marker = Some(next),
            _ => break,
        }
    }
    Ok(parts)
}

async fn oss_upload_part(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
    part_number: i32,
    body: &[u8],
) -> Result<String, CoreError> {
    let url = format!(
        "https://{host}/{}?partNumber={part_number}&uploadId={upload_id}",
        session.object
    );
    let date = gmt_now();
    let canonical_headers = format!("x-oss-security-token:{}\n", token.security_token);
    let resource = format!(
        "/{}/{}?partNumber={part_number}&uploadId={upload_id}",
        session.bucket, session.object
    );
    let signature = oss_sign(
        &token.access_key_secret,
        "PUT",
        "",
        "application/octet-stream",
        &date,
        &canonical_headers,
        &resource,
    )?;
    let authorization = format!("OSS {}:{}", token.access_key_id, signature);
    let response = http
        .raw_client()
        .put(&url)
        .header("Date", &date)
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", authorization)
        .header("x-oss-security-token", &token.security_token)
        .timeout(OSS_REQUEST_TIMEOUT)
        .body(body.to_vec())
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;
    if !response.status().is_success() {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or(CoreError::INVALID_RESPONSE)?;
    Ok(etag)
}

async fn oss_complete_multipart(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
    etags: &[(i32, String)],
) -> Result<(), CoreError> {
    let url = format!("https://{host}/{}?uploadId={upload_id}", session.object);
    let date = gmt_now();
    let callback_b64 = b64(&session.callback);
    let callback_var_b64 = b64(&session.callback_var);
    let canonical_headers = format!(
        "x-oss-callback:{callback_b64}\nx-oss-callback-var:{callback_var_b64}\nx-oss-security-token:{}\n",
        token.security_token
    );
    let resource = format!(
        "/{}/{}?uploadId={upload_id}",
        session.bucket, session.object
    );
    let signature = oss_sign(
        &token.access_key_secret,
        "POST",
        "",
        "application/xml",
        &date,
        &canonical_headers,
        &resource,
    )?;
    let authorization = format!("OSS {}:{}", token.access_key_id, signature);
    let mut xml = String::from("<CompleteMultipartUpload>");
    for (number, etag) in etags {
        xml.push_str(&format!(
            "<Part><PartNumber>{number}</PartNumber><ETag>{etag}</ETag></Part>"
        ));
    }
    xml.push_str("</CompleteMultipartUpload>");

    let response = http
        .raw_client()
        .post(&url)
        .header("Date", &date)
        .header("Content-Type", "application/xml")
        .header("Authorization", authorization)
        .header("x-oss-security-token", &token.security_token)
        .header("x-oss-callback", &callback_b64)
        .header("x-oss-callback-var", &callback_var_b64)
        .timeout(OSS_REQUEST_TIMEOUT)
        .body(xml)
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;
    verify_callback_response(response).await?;
    Ok(())
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let value = xml[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_init_instant_and_upload() {
        let instant = json!({
            "state": 1,
            "data": {
                "status": 2,
                "pick_code": "",
                "file_id": "123",
                "target": "U_1_0"
            }
        });
        let parsed = parse_upload_init(&instant).unwrap();
        assert_eq!(parsed.status, 2);

        let need_upload = json!({
            "state": true,
            "data": {
                "status": 1,
                "pick_code": "abc",
                "bucket": "bucket",
                "object": "obj/key",
                "callback": {
                    "callback": "{\"foo\":1}",
                    "callback_var": "{\"bar\":2}"
                }
            }
        });
        let parsed = parse_upload_init(&need_upload).unwrap();
        assert_eq!(parsed.status, 1);
        assert_eq!(parsed.pick_code.as_deref(), Some("abc"));
        assert_eq!(parsed.bucket.as_deref(), Some("bucket"));
        assert_eq!(parsed.callback.as_deref(), Some("{\"foo\":1}"));
    }

    #[test]
    fn parses_sign_check_and_token() {
        assert_eq!(parse_sign_check("10-20").unwrap(), (10, 20));
        let token = json!({
            "state": 1,
            "data": {
                "endpoint": "https://oss-cn-shenzhen.aliyuncs.com",
                "AccessKeyId": "id",
                "AccessKeySecret": "secret",
                "SecurityToken": "sts",
                "expiration": "2026-01-01T00:00:00Z"
            }
        });
        let parsed = parse_upload_token(&token).unwrap();
        assert_eq!(parsed.access_key_id, "id");
        assert_eq!(
            oss_host(&parsed, "mybucket").unwrap(),
            "mybucket.oss-cn-shenzhen.aliyuncs.com"
        );
    }

    #[test]
    fn list_parts_signature_includes_upload_id() {
        let upload_id = "upid-1";
        let resource = format!("/{}/{}?uploadId={upload_id}", "bkt", "obj");
        assert!(resource.contains("?uploadId=upid-1"));
        let headers = "x-oss-security-token:tok\n";
        let date = "Mon, 01 Jan 2024 00:00:00 GMT";
        let signed = oss_sign("secret", "GET", "", "", date, headers, &resource).unwrap();
        let legacy = format!("/{}/{}?uploadId", "bkt", "obj");
        let legacy_signed = oss_sign("secret", "GET", "", "", date, headers, &legacy).unwrap();
        assert_ne!(signed, legacy_signed);

        let source = include_str!("upload.rs");
        let start = source.find("async fn oss_list_parts(").unwrap();
        let body = &source[start..];
        let end = body.find("\nasync fn ").unwrap();
        let body = &body[..end];
        assert!(body.contains("?uploadId={upload_id}"));
        assert!(!body.contains("?uploadId\""));
    }

    #[test]
    fn target_and_part_size_helpers() {
        assert_eq!(target_param("0"), "U_1_0");
        assert_eq!(cal_part_size(1024), DEFAULT_PART_SIZE);
        assert!(cal_part_size(200 * 1024 * 1024) >= DEFAULT_PART_SIZE);
    }

    #[test]
    fn parses_oss_callback_body() {
        let ok = parse_callback_body(r#"{"state":true,"data":{"pick_code":"PC1"}}"#).unwrap();
        assert_eq!(ok.as_deref(), Some("PC1"));
        let numeric_state = parse_callback_body(r#"{"state":1,"data":{}}"#).unwrap();
        assert_eq!(numeric_state, None);

        assert_eq!(
            parse_callback_body(r#"{"state":false,"data":{}}"#).unwrap_err(),
            CoreError::UPSTREAM_REJECTED
        );
        assert_eq!(
            parse_callback_body(r#"{"state":0,"data":{}}"#).unwrap_err(),
            CoreError::UPSTREAM_REJECTED
        );
        assert_eq!(
            parse_callback_body("").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        assert_eq!(
            parse_callback_body("not json").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn rejects_bad_folder_id() {
        assert_eq!(
            normalize_folder_id("abc").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(normalize_folder_id("").unwrap(), "0");
    }

    #[test]
    fn expands_nested_dirs_and_caps_batch() {
        let root = std::env::temp_dir().join(format!("yun115-expand-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("root.txt"), b"1").unwrap();
        std::fs::write(root.join("a/one.txt"), b"2").unwrap();
        std::fs::write(root.join("a/b/two.txt"), b"3").unwrap();
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 3);
        assert!(!result.truncated);
        assert!(result.scanned_dirs >= 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expand_builds_relative_dirs_and_skips_hidden() {
        let root = std::env::temp_dir().join(format!("yun115-tree-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sub/inner")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("top.txt"), b"1").unwrap();
        std::fs::write(root.join("sub/one.txt"), b"2").unwrap();
        std::fs::write(root.join("sub/inner/deep.txt"), b"3").unwrap();
        std::fs::write(root.join("sub/.secret"), b"4").unwrap();
        std::fs::write(root.join(".hidden/ignored.txt"), b"5").unwrap();
        let root_name = root.file_name().unwrap().to_str().unwrap();
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 3);
        assert_eq!(
            result.folders,
            vec![
                root_name.to_owned(),
                format!("{root_name}/sub"),
                format!("{root_name}/sub/inner"),
            ]
        );
        let top = result
            .files
            .iter()
            .find(|file| file.relative_path == format!("{root_name}/top.txt"))
            .unwrap();
        assert_eq!(top.relative_dir, root_name);
        let deep = result
            .files
            .iter()
            .find(|file| file.relative_path == format!("{root_name}/sub/inner/deep.txt"))
            .unwrap();
        assert_eq!(deep.relative_dir, format!("{root_name}/sub/inner"));
        assert!(result.skipped >= 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expand_prefixes_relative_paths_when_multiple_dir_roots() {
        let left = std::env::temp_dir().join(format!("yun115-L-{}", Uuid::new_v4()));
        let right = std::env::temp_dir().join(format!("yun115-R-{}", Uuid::new_v4()));
        std::fs::create_dir_all(left.join("same")).unwrap();
        std::fs::create_dir_all(right.join("same")).unwrap();
        std::fs::write(left.join("same/a.txt"), b"1").unwrap();
        std::fs::write(right.join("same/b.txt"), b"2").unwrap();
        let left_name = left.file_name().unwrap().to_string_lossy().into_owned();
        let right_name = right.file_name().unwrap().to_string_lossy().into_owned();
        let result = expand_local_paths(vec![
            left.to_string_lossy().into_owned(),
            right.to_string_lossy().into_owned(),
        ])
        .unwrap();
        assert_eq!(result.files.len(), 2);
        assert!(
            result
                .files
                .iter()
                .any(|file| file.relative_path == format!("{left_name}/same/a.txt"))
        );
        assert!(
            result
                .files
                .iter()
                .any(|file| file.relative_path == format!("{right_name}/same/b.txt"))
        );
        let _ = std::fs::remove_dir_all(&left);
        let _ = std::fs::remove_dir_all(&right);
    }

    #[test]
    fn expand_keeps_bare_names_for_flat_files() {
        let dir = std::env::temp_dir().join(format!("yun115-flat-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("plain.txt");
        std::fs::write(&file, b"1").unwrap();
        let result = expand_local_paths(vec![file.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].relative_path, "plain.txt");
        assert_eq!(result.files[0].relative_dir, "");
        assert!(result.folders.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_relative_dir_rejects_traversal() {
        assert!(split_relative_dir("").unwrap().is_empty());
        assert_eq!(split_relative_dir("a/b").unwrap(), vec!["a", "b"]);
        assert_eq!(
            split_relative_dir("a/../b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(
            split_relative_dir("a//b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(
            split_relative_dir("a\\b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
    }

    fn sample_upload_manager(data_directory: PathBuf) -> UploadManager {
        let http = HttpClient::new().unwrap();
        let auth = Arc::new(AuthManager::new_test(http.clone(), "123456".to_owned()));
        let task_directory = data_directory.join(TASKS_DIRECTORY);
        // 测试显式领取/释放 worker，避免后台调度访问真实账号或让队列断言竞态。
        let tasks = load_task_records(&task_directory)
            .into_iter()
            .map(|record| (record.id.clone(), restore_task(record)))
            .collect();
        UploadManager {
            inner: Arc::new(ManagerInner {
                auth,
                http,
                tasks: RwLock::new(tasks),
                sink: Arc::new(|_| {}),
                wake: Notify::new(),
                active: AsyncMutex::new(0),
                task_directory,
                persist_lock: AsyncMutex::new(()),
                persist_wake: Notify::new(),
            }),
        }
    }

    async fn add_test_upload(manager: &UploadManager, name: &str) -> Arc<UploadTask> {
        let local = manager.inner.task_directory.parent().unwrap().join(name);
        std::fs::write(&local, b"synthetic upload").unwrap();
        let task = prepare_local_file(local.to_str().unwrap(), "0", "").unwrap();
        manager
            .inner
            .tasks
            .write()
            .await
            .insert(task.id.clone(), task.clone());
        task
    }

    #[tokio::test]
    async fn saturated_queue_keeps_waiting_tasks_queued_and_advances_after_completion() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upqueue-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        for name in ["one.txt", "two.txt", "three.txt"] {
            add_test_upload(&manager, name).await;
        }
        for remaining in (1..=3).rev() {
            let task = manager.inner.claim_next_task().await.unwrap();
            assert_eq!(task.view_async().await.status, UploadStatus::Hashing);
            assert!(manager.inner.claim_next_task().await.is_none());
            let snapshot = manager.snapshot().await;
            assert_eq!(
                snapshot
                    .iter()
                    .filter(|t| t.status == UploadStatus::Hashing)
                    .count(),
                1
            );
            assert_eq!(
                snapshot
                    .iter()
                    .filter(|t| t.status == UploadStatus::Queued)
                    .count(),
                remaining - 1
            );
            task.set_completed(&manager.inner.sink, false).await;
            manager.inner.finish_worker(&task).await;
        }
        assert!(manager.inner.claim_next_task().await.is_none());
        assert!(
            manager
                .snapshot()
                .await
                .iter()
                .all(|t| t.status == UploadStatus::Completed)
        );
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn pause_interrupts_in_flight_work_and_immediate_resume_waits_for_its_exit() {
        use std::sync::atomic::{AtomicBool, Ordering};

        struct Dropped(Arc<AtomicBool>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let data_dir = std::env::temp_dir().join(format!("yun115-upstop-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let task = add_test_upload(&manager, "one.txt").await;
        let worker = manager.inner.claim_next_task().await.unwrap();
        let dropped = Arc::new(AtomicBool::new(false));
        let guard = Dropped(dropped.clone());
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let running = tokio::spawn(async move {
            worker
                .run_until_stopped(async move {
                    let _guard = guard;
                    started_tx.send(()).unwrap();
                    std::future::pending::<()>().await;
                    Ok(())
                })
                .await
        });
        started_rx.await.unwrap();
        assert_eq!(
            manager.pause(&task.id).await.unwrap().status,
            UploadStatus::Paused
        );
        assert_eq!(
            manager.resume(&task.id).await.unwrap().status,
            UploadStatus::Queued
        );
        assert!(task.is_stopped());
        assert!(manager.inner.claim_next_task().await.is_none());
        // 旧 worker 的迟到回调不得覆盖已暂停/重新排队的状态。
        task.set_progress(&manager.inner.sink, 12, UploadStatus::Uploading)
            .await;
        task.set_failed(&manager.inner.sink, CoreError::NETWORK)
            .await;
        task.set_completed(&manager.inner.sink, false).await;
        assert_eq!(task.view_async().await.status, UploadStatus::Queued);
        tokio::time::timeout(Duration::from_secs(1), running)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(dropped.load(Ordering::SeqCst));
        manager.inner.finish_worker(&task).await;
        assert_eq!(manager.inner.claim_next_task().await.unwrap().id, task.id);
        assert!(!task.is_stopped());
        manager.cancel(&task.id).await.unwrap();
        manager.inner.finish_worker(&task).await;
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn paused_upload_survives_restart_with_confirmed_parts_and_can_resume() {
        let data_dir = std::env::temp_dir().join(format!("yun115-uppause-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let task = add_test_upload(&manager, "one.txt").await;
        {
            let mut state = task.state.lock().await;
            state.upload_id = Some("synthetic-session".into());
            state.part_size = Some(5);
            state.uploaded_parts = vec![UploadPart {
                number: 1,
                etag: "synthetic-etag".into(),
            }];
            state.bytes_done = 5;
        }
        manager.pause(&task.id).await.unwrap();
        let restored = sample_upload_manager(data_dir.clone());
        let view = restored.snapshot().await.pop().unwrap();
        assert_eq!(view.status, UploadStatus::Paused);
        assert_eq!(view.bytes_done, 5);
        assert!(view.error.is_none());
        assert!(restored.inner.claim_next_task().await.is_none());
        assert_eq!(
            restored.resume(&task.id).await.unwrap().status,
            UploadStatus::Queued
        );
        let resumed = restored.inner.claim_next_task().await.unwrap();
        let record = resumed.record().await;
        assert_eq!(record.upload_id.as_deref(), Some("synthetic-session"));
        assert_eq!(record.uploaded_parts.len(), 1);
        assert_eq!(record.part_size, Some(5));
        let persisted =
            std::fs::read_to_string(data_dir.join(TASKS_DIRECTORY).join(TASKS_FILE)).unwrap();
        for forbidden in ["pickCode", "fileSha1", "accessToken", "refreshToken"] {
            assert!(!persisted.contains(forbidden));
        }
        restored.inner.finish_worker(&resumed).await;
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn queued_pause_cancel_retry_and_terminal_state_guards() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upstate-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let task = add_test_upload(&manager, "one.txt").await;
        assert_eq!(
            manager.resume(&task.id).await.unwrap_err(),
            CoreError::UPLOAD_STATE_INVALID
        );
        manager.pause(&task.id).await.unwrap();
        manager.pause(&task.id).await.unwrap();
        assert!(manager.inner.claim_next_task().await.is_none());
        task.set_progress(&manager.inner.sink, 12, UploadStatus::Uploading)
            .await;
        assert_eq!(task.view_async().await.status, UploadStatus::Paused);
        assert_eq!(
            manager.cancel(&task.id).await.unwrap().status,
            UploadStatus::Cancelled
        );
        assert_eq!(
            manager.resume(&task.id).await.unwrap_err(),
            CoreError::UPLOAD_STATE_INVALID
        );
        manager.retry(&task.id).await.unwrap();
        let worker = manager.inner.claim_next_task().await.unwrap();
        worker.set_completed(&manager.inner.sink, true).await;
        manager.inner.finish_worker(&worker).await;
        assert_eq!(
            manager.pause(&task.id).await.unwrap_err(),
            CoreError::UPLOAD_STATE_INVALID
        );
        assert_eq!(
            manager.cancel(&task.id).await.unwrap().status,
            UploadStatus::Completed
        );
        assert_eq!(
            manager.retry(&task.id).await.unwrap_err(),
            CoreError::UPLOAD_BUSY
        );
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn persistence_waits_for_state_instead_of_losing_checkpoint_on_contention() {
        let data_dir = std::env::temp_dir().join(format!("yun115-uplock-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let task = add_test_upload(&manager, "one.txt").await;
        let mut state = task.state.lock().await;
        state.status = UploadStatus::Paused;
        state.upload_id = Some("synthetic-session".into());
        let snapshot = task.record();
        tokio::pin!(snapshot);
        assert!(
            tokio::time::timeout(Duration::from_millis(10), &mut snapshot)
                .await
                .is_err()
        );
        drop(state);
        let record = snapshot.await;
        assert_eq!(record.status, UploadStatus::Paused);
        assert_eq!(record.upload_id.as_deref(), Some("synthetic-session"));
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn stopped_worker_releases_capacity_for_the_next_upload() {
        let data_dir = std::env::temp_dir().join(format!("yun115-uprelease-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        add_test_upload(&manager, "one.txt").await;
        add_test_upload(&manager, "two.txt").await;
        let first = manager.inner.claim_next_task().await.unwrap();
        manager.pause(&first.id).await.unwrap();
        // 停止信号已置位，真实 runner 必须在访问鉴权/网络前退出并释放容量。
        run_upload_task(&manager.inner, first.clone()).await;
        assert_eq!(*manager.inner.active.lock().await, 0);
        assert!(!first.state.lock().await.worker_running);
        let next = manager.inner.claim_next_task().await.unwrap();
        assert_ne!(next.id, first.id);
        manager.cancel(&next.id).await.unwrap();
        run_upload_task(&manager.inner, next).await;
        assert_eq!(*manager.inner.active.lock().await, 0);
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn source_change_discards_old_parts_but_unchanged_file_keeps_them() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upsource-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let task = add_test_upload(&manager, "one.txt").await;
        {
            let mut state = task.state.lock().await;
            state.upload_id = Some("synthetic-session".into());
            state.part_size = Some(5);
            state.uploaded_parts = vec![UploadPart {
                number: 1,
                etag: "synthetic-etag".into(),
            }];
            state.bytes_done = 5;
        }
        task.prepare_source().await.unwrap();
        assert_eq!(task.record().await.uploaded_parts.len(), 1);
        // 保持亚秒部分相同，仅改变整秒，覆盖旧版只比较 mtime_nsec 的漏洞。
        let modified = std::fs::metadata(&task.local_path)
            .unwrap()
            .modified()
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(&task.local_path)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(modified + Duration::from_secs(1)))
            .unwrap();
        task.prepare_source().await.unwrap();
        let record = task.record().await;
        assert!(record.upload_id.is_none());
        assert!(record.uploaded_parts.is_empty());
        assert!(record.part_size.is_none());
        assert_eq!(task.view_async().await.bytes_done, 0);
        std::fs::write(&task.local_path, b"changed size").unwrap();
        assert_eq!(
            task.prepare_source().await.unwrap_err(),
            CoreError::UPLOAD_PATH_INVALID
        );
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn persists_and_restores_interrupted_tasks() {
        let data_dir = std::env::temp_dir().join(format!("yun115-uppersist-{}", Uuid::new_v4()));
        let local = data_dir.join("source.txt");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(&local, b"1").unwrap();
        let manager = sample_upload_manager(data_dir.clone());
        let outcomes = manager
            .enqueue_paths(
                &manager.inner.http.clone(),
                "token",
                "0",
                vec![UploadItem {
                    local_path: local.to_string_lossy().into_owned(),
                    relative_dir: String::new(),
                    relative_path: String::new(),
                }],
            )
            .await
            .unwrap();
        assert!(outcomes[0].task.is_some());
        assert_eq!(
            outcomes[0].task.as_ref().unwrap().status,
            UploadStatus::Queued
        );
        manager.inner.persist().await.unwrap();

        let tasks_path = data_dir.join(TASKS_DIRECTORY).join(TASKS_FILE);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&tasks_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }

        // 重启：新管理器把进行中任务恢复为中断失败。
        let restored = sample_upload_manager(data_dir.clone());
        let snapshot = restored.snapshot().await;
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].status, UploadStatus::Failed);
        assert_eq!(
            snapshot[0].error.as_ref().map(|error| error.code),
            Some(CoreError::UPLOAD_INTERRUPTED.code)
        );
        // 中断任务可重试。
        assert!(restored.retry(&snapshot[0].id).await.is_ok());
        let _ = std::fs::remove_dir_all(data_dir);
    }

    #[tokio::test]
    async fn rejects_duplicate_active_upload_in_batch() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upconflict-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&data_dir).unwrap();
        let local = data_dir.join("dup.txt");
        std::fs::write(&local, b"1").unwrap();
        let manager = sample_upload_manager(data_dir.clone());
        let item = UploadItem {
            local_path: local.to_string_lossy().into_owned(),
            relative_dir: String::new(),
            relative_path: String::new(),
        };
        let outcomes = manager
            .enqueue_paths(
                &manager.inner.http.clone(),
                "token",
                "0",
                vec![item.clone(), item],
            )
            .await
            .unwrap();
        assert!(outcomes[0].task.is_some());
        assert_eq!(
            outcomes[1].error.as_ref().map(|error| error.code),
            Some(CoreError::UPLOAD_TASK_CONFLICT.code)
        );
        let _ = std::fs::remove_dir_all(data_dir);
    }

    #[tokio::test]
    async fn restores_terminal_status_without_error() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upterminal-{}", Uuid::new_v4()));
        let tasks_dir = data_dir.join(TASKS_DIRECTORY);
        std::fs::create_dir_all(&tasks_dir).unwrap();
        std::fs::write(
            tasks_dir.join(TASKS_FILE),
            r#"{"version":1,"tasks":[{"id":"done1","fileName":"a.txt","relativePath":"","localPath":"/tmp/a.txt","targetFolderId":"0","bytesTotal":10,"status":"completed","errorCode":null,"createdAt":100}]}"#,
        )
        .unwrap();
        let manager = sample_upload_manager(data_dir.clone());
        let snapshot = manager.snapshot().await;
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].status, UploadStatus::Completed);
        assert_eq!(snapshot[0].bytes_done, snapshot[0].bytes_total);
        assert!(snapshot[0].error.is_none());
        let _ = std::fs::remove_dir_all(data_dir);
    }

    #[test]
    fn merges_parts_preferring_remote() {
        let local = vec![
            UploadPart {
                number: 1,
                etag: "L1".into(),
            },
            UploadPart {
                number: 3,
                etag: "L3".into(),
            },
        ];
        let remote = vec![
            UploadPart {
                number: 2,
                etag: "R2".into(),
            },
            UploadPart {
                number: 3,
                etag: "R3b".into(),
            },
        ];
        let merged = merge_parts(&local, &remote);
        assert_eq!(
            merged,
            vec![
                UploadPart {
                    number: 1,
                    etag: "L1".into()
                },
                UploadPart {
                    number: 2,
                    etag: "R2".into()
                },
                UploadPart {
                    number: 3,
                    etag: "R3b".into()
                },
            ]
        );
    }

    #[test]
    fn uploaded_bytes_respects_part_boundaries() {
        let total = 50u64;
        let part_size = 20u64;
        // 第 1/2/3 片已传：20 + 20 + 10 = 50（第 4 片越界记 0）
        assert_eq!(uploaded_bytes_from_parts(&[1, 2, 3], part_size, total), 50);
        assert_eq!(uploaded_bytes_from_parts(&[1, 2, 4], part_size, total), 40);
        assert_eq!(uploaded_bytes_from_parts(&[1], part_size, total), 20);
        assert_eq!(uploaded_bytes_from_parts(&[3], part_size, total), 10);
        assert_eq!(uploaded_bytes_from_parts(&[], part_size, total), 0);
        assert_eq!(uploaded_bytes_from_parts(&[0], part_size, total), 0);
    }

    #[test]
    fn parses_list_parts_xml_with_quoted_etags() {
        let xml = r#"<?xml version="1.0"?>
<ListPartsResult>
  <IsTruncated>true</IsTruncated>
  <NextPartNumberMarker>2</NextPartNumberMarker>
  <Part><PartNumber>1</PartNumber><ETag>"ABC123"</ETag><Size>100</Size></Part>
  <Part><PartNumber>2</PartNumber><ETag>"DEF456"</ETag><Size>50</Size></Part>
</ListPartsResult>"#;
        let parts = parse_list_parts_xml(xml);
        assert_eq!(
            parts,
            vec![
                UploadPart {
                    number: 1,
                    etag: "ABC123".into()
                },
                UploadPart {
                    number: 2,
                    etag: "DEF456".into()
                },
            ]
        );
        assert_eq!(list_parts_truncated(xml), Some(2));
        let last = r#"<ListPartsResult><IsTruncated>false</IsTruncated></ListPartsResult>"#;
        assert_eq!(list_parts_truncated(last), None);
    }

    #[test]
    fn task_record_round_trips_resume_state() {
        let record = TaskRecord {
            id: "t1".into(),
            file_name: "a.bin".into(),
            relative_path: "d/a.bin".into(),
            local_path: "/tmp/a.bin".into(),
            target_folder_id: "9".into(),
            bytes_total: 100,
            status: UploadStatus::Failed,
            error_code: Some(CoreError::UPLOAD_INTERRUPTED.code.to_owned()),
            created_at: 42,
            upload_id: Some("uid-1".into()),
            uploaded_parts: vec![UploadPart {
                number: 1,
                etag: "E1".into(),
            }],
            part_size: Some(50),
            source_mtime_ns: Some(777),
        };
        let file = TaskFile {
            version: TASKS_VERSION,
            tasks: vec![record.clone()],
        };
        let bytes = serde_json::to_vec(&file).unwrap();
        let parsed: TaskFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed.tasks[0].upload_id.as_deref(), Some("uid-1"));
        assert_eq!(parsed.tasks[0].uploaded_parts.len(), 1);
        assert_eq!(parsed.tasks[0].part_size, Some(50));
        // 旧版记录（无续传字段）可读取。
        let legacy: TaskFile = serde_json::from_slice(
            br#"{"version":1,"tasks":[{"id":"t2","fileName":"b.txt","relativePath":"","localPath":"/tmp/b.txt","targetFolderId":"0","bytesTotal":5,"status":"completed","errorCode":null,"createdAt":1}]}"#,
        )
        .unwrap();
        assert_eq!(legacy.tasks[0].upload_id, None);
        assert!(legacy.tasks[0].uploaded_parts.is_empty());
    }

    #[test]
    fn truncates_when_over_batch() {
        let root = std::env::temp_dir().join(format!("yun115-expand-cap-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for i in 0..(MAX_UPLOAD_BATCH + 5) {
            std::fs::write(root.join(format!("f{i}.txt")), b"x").unwrap();
        }
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), MAX_UPLOAD_BATCH);
        assert!(result.truncated);
        let _ = std::fs::remove_dir_all(&root);
    }

    async fn insert_upload(
        manager: &UploadManager,
        name: &str,
        created_at: i64,
    ) -> Arc<UploadTask> {
        let local = manager.inner.task_directory.parent().unwrap().join(name);
        std::fs::write(&local, b"synthetic upload").unwrap();
        let mut task = prepare_local_file(local.to_str().unwrap(), "0", "").unwrap();
        Arc::get_mut(&mut task).unwrap().created_at = created_at;
        manager
            .inner
            .tasks
            .write()
            .await
            .insert(task.id.clone(), task.clone());
        task
    }

    #[tokio::test]
    async fn remove_tasks_drops_records_without_deleting_sources() {
        let data_dir = std::env::temp_dir().join(format!("yun115-uprm-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let queued = insert_upload(&manager, "queued.txt", 1).await;
        let done = insert_upload(&manager, "done.txt", 2).await;
        {
            let mut state = done.state.lock().await;
            state.status = UploadStatus::Completed;
        }
        let queued_path = queued.local_path.clone();
        let done_path = done.local_path.clone();

        assert!(manager.remove_tasks(&[]).await.unwrap().is_empty());
        assert_eq!(
            manager
                .remove_tasks(&[queued.id.clone(), done.id.clone(), "missing".to_owned()])
                .await
                .unwrap(),
            vec![queued.id.clone(), done.id.clone()]
        );
        assert_eq!(queued.state.lock().await.status, UploadStatus::Cancelled);
        assert!(queued.state.lock().await.removed);
        assert_eq!(done.state.lock().await.status, UploadStatus::Completed);
        assert!(done.state.lock().await.removed);
        assert!(queued_path.is_file());
        assert!(done_path.is_file());
        assert!(manager.snapshot().await.is_empty());
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn clear_completed_removes_only_completed() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upclr-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let done = insert_upload(&manager, "done.txt", 1).await;
        let queued = insert_upload(&manager, "queued.txt", 2).await;
        done.state.lock().await.status = UploadStatus::Completed;
        let done_path = done.local_path.clone();

        let mut removed = manager.clear_completed().await.unwrap();
        removed.sort();
        assert_eq!(removed, vec![done.id.clone()]);
        assert!(done_path.is_file());
        let snapshot = manager.snapshot().await;
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].id, queued.id);
        assert_eq!(snapshot[0].status, UploadStatus::Queued);
        assert!(manager.clear_completed().await.unwrap().is_empty());
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn pause_all_and_start_all_transition_upload_tasks() {
        let data_dir = std::env::temp_dir().join(format!("yun115-upall-{}", Uuid::new_v4()));
        let manager = sample_upload_manager(data_dir.clone());
        let queued = insert_upload(&manager, "queued.txt", 1).await;
        let uploading = insert_upload(&manager, "uploading.txt", 2).await;
        let paused = insert_upload(&manager, "paused.txt", 3).await;
        let failed = insert_upload(&manager, "failed.txt", 4).await;
        let completed = insert_upload(&manager, "completed.txt", 5).await;
        {
            let mut state = uploading.state.lock().await;
            state.status = UploadStatus::Uploading;
            state.speed_bps = 2048;
            state.bytes_done = 4;
        }
        paused.state.lock().await.status = UploadStatus::Paused;
        {
            let mut state = failed.state.lock().await;
            state.status = UploadStatus::Failed;
            state.bytes_done = 9;
            state.instant = true;
        }
        completed.state.lock().await.status = UploadStatus::Completed;

        let paused_views = manager.pause_all().await.unwrap();
        assert_eq!(
            paused_views
                .iter()
                .map(|view| view.id.as_str())
                .collect::<Vec<_>>(),
            vec![queued.id.as_str(), uploading.id.as_str()]
        );
        assert!(
            paused_views
                .iter()
                .all(|view| view.status == UploadStatus::Paused && view.speed_bps == 0)
        );
        assert_eq!(paused_views[0].created_at, 1);
        assert_eq!(paused_views[1].created_at, 2);

        let started = manager.start_all().await.unwrap();
        assert_eq!(
            started
                .iter()
                .map(|view| (view.id.as_str(), view.bytes_done, view.instant))
                .collect::<Vec<_>>(),
            vec![
                (queued.id.as_str(), 0, false),
                (uploading.id.as_str(), 4, false),
                (paused.id.as_str(), 0, false),
                (failed.id.as_str(), 0, false),
            ]
        );
        assert!(
            started
                .iter()
                .all(|view| view.status == UploadStatus::Queued && view.speed_bps == 0)
        );
        let snapshot = manager.snapshot().await;
        assert_eq!(snapshot.len(), 5);
        assert!(
            snapshot
                .iter()
                .any(|view| view.id == completed.id && view.status == UploadStatus::Completed)
        );
        assert_eq!(
            snapshot
                .iter()
                .map(|view| view.created_at)
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );
        std::fs::remove_dir_all(data_dir).unwrap();
    }
}

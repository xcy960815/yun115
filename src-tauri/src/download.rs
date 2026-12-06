//! 单文件云下载引擎：官方取地址、流式落地、SHA-1 校验、原子发布。
//!
//! pick_code、SHA-1 与下载地址只经由 files 模块取得并在本模块内使用，
//! 不进入任务状态、前端事件或错误消息。

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock, watch};
use tokio::time::timeout;

use crate::auth::AuthManager;
use crate::clock::now_ms;
use crate::error::CoreError;
use crate::files::{get_download_source, get_download_url};
use crate::http::HttpClient;
use crate::storage::{ensure_private_directory, write_json_atomic};

/// 单块读停滞上限；超过视为断流，失败后可从已落盘数据断点续传。
const CHUNK_STALL_LIMIT: Duration = Duration::from_secs(30);
/// 进度事件的最低间隔；事件只携带任务 ID 与数字进度。
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
const READ_BUFFER_CAPACITY: usize = 256 * 1024;
pub(crate) const TEMP_DIR_NAME: &str = ".115free-next-download";
pub(crate) const PART_SUFFIX: &str = ".part";
const TASKS_DIRECTORY: &str = "downloads";
const TASKS_FILE: &str = "tasks.json";
const TASKS_TEMP_FILE: &str = ".tasks.json.tmp";
const TASKS_VERSION: u32 = 1;
const MAX_BATCH_FILES: usize = 500;
/// 只清理最旧的终态记录，任务文件不会随使用时长无限增长。
const MAX_TASK_RECORDS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

impl DownloadStatus {
    fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskControl {
    Run,
    Pause,
    Cancel,
}

/// 下载并发与全局限速的共享句柄；设置保存后无需重建管理器。
#[derive(Clone)]
pub struct DownloadLimits {
    inner: Arc<DownloadLimitsInner>,
}

struct DownloadLimitsInner {
    state: std::sync::RwLock<LimitsState>,
    changed: Notify,
    active: Mutex<usize>,
    next_slot: AsyncMutex<tokio::time::Instant>,
}

#[derive(Clone, Copy)]
struct LimitsState {
    concurrency: usize,
    rate_limit_bps: u64,
}

impl DownloadLimits {
    pub fn new(concurrency: u8, rate_limit_kib: u32) -> Self {
        Self {
            inner: Arc::new(DownloadLimitsInner {
                state: std::sync::RwLock::new(LimitsState {
                    concurrency: usize::from(concurrency),
                    rate_limit_bps: u64::from(rate_limit_kib) * 1024,
                }),
                changed: Notify::new(),
                active: Mutex::new(0),
                next_slot: AsyncMutex::new(tokio::time::Instant::now()),
            }),
        }
    }

    pub fn update(&self, concurrency: u8, rate_limit_kib: u32) {
        {
            let mut state = self
                .inner
                .state
                .write()
                .unwrap_or_else(|poison| poison.into_inner());
            state.concurrency = usize::from(concurrency);
            state.rate_limit_bps = u64::from(rate_limit_kib) * 1024;
        }
        self.inner.changed.notify_waiters();
    }

    fn concurrency(&self) -> usize {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .concurrency
    }

    fn rate_limit_bps(&self) -> u64 {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .rate_limit_bps
    }
}

struct SlotGate {
    limits: DownloadLimits,
}

struct SlotGuard {
    gate: Arc<SlotGate>,
}

impl SlotGate {
    fn new(limits: DownloadLimits) -> Arc<Self> {
        Arc::new(Self { limits })
    }

    fn wake_one(&self) {
        self.limits.inner.changed.notify_one();
    }

    async fn acquire(self: &Arc<Self>) -> SlotGuard {
        loop {
            let notified = self.limits.inner.changed.notified();
            {
                let mut active = self
                    .limits
                    .inner
                    .active
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                if *active < self.limits.concurrency() {
                    *active += 1;
                    return SlotGuard { gate: self.clone() };
                }
            }
            notified.await;
        }
    }
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let mut active = self
            .gate
            .limits
            .inner
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *active = active.saturating_sub(1);
        drop(active);
        // 每个释放的槽位只唤醒一个等待者，避免大批量任务同时争抢。
        self.gate.limits.inner.changed.notify_one();
    }
}

struct RateGate {
    limits: DownloadLimits,
}

impl RateGate {
    fn new(limits: DownloadLimits) -> Self {
        Self { limits }
    }

    /// 预留全局限速时间片；0 表示不限速。
    async fn wait(&self, bytes: usize) {
        let rate = self.limits.rate_limit_bps();
        if rate == 0 || bytes == 0 {
            return;
        }
        let delay = {
            let mut next_slot = self.limits.inner.next_slot.lock().await;
            let now = tokio::time::Instant::now();
            let start = (*next_slot).max(now);
            *next_slot = start + Duration::from_secs_f64(bytes as f64 / rate as f64);
            start.saturating_duration_since(now)
        };
        tokio::time::sleep(delay).await;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTaskView {
    pub id: String,
    pub file_id: String,
    pub file_name: String,
    pub destination: String,
    pub status: DownloadStatus,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: u64,
    pub created_at: i64,
    pub error: Option<CoreError>,
}

pub type DownloadSink = Arc<dyn Fn(&DownloadTaskView) + Send + Sync>;

/// 批量下载项由 core 校验相对路径后才拼接目标目录，拒绝绝对路径与 `..` 越界。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDownloadItem {
    pub file_id: String,
    pub relative_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDownloadOutcome {
    pub relative_path: String,
    pub task: Option<DownloadTaskView>,
    pub error: Option<CoreError>,
}

#[derive(Debug)]
struct TaskState {
    status: DownloadStatus,
    /// 已移出队列；emit 不再把任务送回界面。
    removed: bool,
    file_name: String,
    bytes_done: u64,
    bytes_total: u64,
    speed_bps: u64,
    error: Option<CoreError>,
}

#[derive(Debug)]
struct DownloadTask {
    id: String,
    file_id: String,
    destination: String,
    temp_dir: PathBuf,
    temp_path: PathBuf,
    created_at: i64,
    state: Mutex<TaskState>,
    control: watch::Sender<TaskControl>,
    /// 同一任务同一时刻只允许一个 worker 操作分片；继续与重试都靠它串行化。
    worker_lock: AsyncMutex<()>,
}

impl DownloadTask {
    fn new(
        id: String,
        file_id: String,
        destination: String,
        temp_dir: PathBuf,
        temp_path: PathBuf,
        created_at: i64,
        state: TaskState,
    ) -> Self {
        let (control, _) = watch::channel(TaskControl::Run);
        Self {
            id,
            file_id,
            destination,
            temp_dir,
            temp_path,
            created_at,
            state: Mutex::new(state),
            control,
            worker_lock: AsyncMutex::new(()),
        }
    }

    fn queued(
        file_id: String,
        destination: String,
        file_name: String,
        temp_dir: PathBuf,
        temp_path: PathBuf,
    ) -> Self {
        Self::new(
            uuid::Uuid::new_v4().to_string(),
            file_id,
            destination,
            temp_dir,
            temp_path,
            now_ms(),
            TaskState {
                status: DownloadStatus::Queued,
                removed: false,
                file_name,
                bytes_done: 0,
                bytes_total: 0,
                speed_bps: 0,
                error: None,
            },
        )
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn file_id(&self) -> &str {
        &self.file_id
    }

    fn status(&self) -> DownloadStatus {
        self.with_state(|state| state.status)
    }

    fn record(&self) -> TaskRecord {
        self.with_state(|state| TaskRecord {
            id: self.id.clone(),
            file_id: self.file_id.clone(),
            file_name: state.file_name.clone(),
            destination: self.destination.clone(),
            status: state.status,
            bytes_done: state.bytes_done,
            bytes_total: state.bytes_total,
            created_at: self.created_at,
        })
    }

    fn control(&self) -> TaskControl {
        *self.control.borrow()
    }

    fn subscribe_control(&self) -> watch::Receiver<TaskControl> {
        self.control.subscribe()
    }

    fn send_control(&self, control: TaskControl) {
        self.control.send_replace(control);
    }

    fn with_state<T>(&self, update: impl FnOnce(&mut TaskState) -> T) -> T {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        update(&mut state)
    }

    fn view(&self) -> DownloadTaskView {
        self.with_state(|state| DownloadTaskView {
            id: self.id.clone(),
            file_id: self.file_id.clone(),
            file_name: state.file_name.clone(),
            destination: self.destination.clone(),
            status: state.status,
            bytes_done: state.bytes_done,
            bytes_total: state.bytes_total,
            speed_bps: state.speed_bps,
            created_at: self.created_at,
            error: state.error,
        })
    }

    fn emit(&self, sink: &DownloadSink) {
        if self.with_state(|state| state.removed) {
            return;
        }
        (sink)(&self.view());
    }

    fn pause_user(&self, sink: &DownloadSink) -> DownloadTaskView {
        let transitioned = self.with_state(|state| {
            if matches!(
                state.status,
                DownloadStatus::Queued | DownloadStatus::Downloading
            ) {
                state.status = DownloadStatus::Paused;
                state.error = None;
                state.speed_bps = 0;
                true
            } else {
                false
            }
        });
        if transitioned {
            self.send_control(TaskControl::Pause);
            self.emit(sink);
        }
        self.view()
    }

    fn resume_user(&self) -> Result<DownloadTaskView, CoreError> {
        self.with_state(|state| {
            if state.status != DownloadStatus::Paused {
                return Err(CoreError::DOWNLOAD_BUSY);
            }
            state.status = DownloadStatus::Queued;
            state.error = None;
            state.speed_bps = 0;
            Ok(())
        })?;
        self.send_control(TaskControl::Run);
        Ok(self.view())
    }

    fn cancel_user(&self, sink: &DownloadSink) -> DownloadTaskView {
        let transitioned = self.with_state(|state| {
            if state.status.is_terminal() {
                false
            } else {
                state.status = DownloadStatus::Cancelled;
                state.error = None;
                state.speed_bps = 0;
                true
            }
        });
        if transitioned {
            self.send_control(TaskControl::Cancel);
            self.emit(sink);
        }
        self.view()
    }

    fn set_downloading(&self, sink: &DownloadSink) {
        let transitioned = self.with_state(|state| {
            if state.status == DownloadStatus::Queued {
                state.status = DownloadStatus::Downloading;
                true
            } else {
                false
            }
        });
        if transitioned {
            self.emit(sink);
        }
    }

    fn set_names_and_total(&self, file_name: &str, bytes_total: u64, sink: &DownloadSink) {
        self.with_state(|state| {
            state.file_name = file_name.to_owned();
            state.bytes_total = bytes_total;
        });
        self.emit(sink);
    }

    fn set_bytes(&self, bytes_done: u64) {
        self.with_state(|state| {
            state.bytes_done = bytes_done;
        });
    }

    fn set_bytes_and_speed(&self, bytes_done: u64, speed_bps: u64) {
        self.with_state(|state| {
            state.bytes_done = bytes_done;
            state.speed_bps = if state.status == DownloadStatus::Downloading {
                speed_bps
            } else {
                0
            };
        });
    }

    fn complete(&self, bytes_done: u64, sink: &DownloadSink) {
        let changed = self.with_state(|state| {
            if matches!(
                state.status,
                DownloadStatus::Completed | DownloadStatus::Cancelled | DownloadStatus::Failed
            ) {
                false
            } else {
                // 发布成功后即使暂停命令抢先改了状态，文件也已经完整落盘。
                state.status = DownloadStatus::Completed;
                state.bytes_done = bytes_done;
                state.speed_bps = 0;
                state.error = None;
                true
            }
        });
        if changed {
            self.emit(sink);
        }
    }

    fn fail(&self, error: CoreError, sink: &DownloadSink) {
        let changed = self.with_state(|state| {
            if matches!(
                state.status,
                DownloadStatus::Queued | DownloadStatus::Downloading
            ) {
                state.status = DownloadStatus::Failed;
                state.speed_bps = 0;
                state.error = Some(error);
                true
            } else {
                false
            }
        });
        if changed {
            self.emit(sink);
        }
    }

    /// 重试回到排队态；暂停中的任务必须先继续或取消。
    fn reset_for_retry(&self) -> Result<DownloadTaskView, CoreError> {
        self.with_state(|state| {
            if !state.status.is_terminal() {
                return Err(CoreError::DOWNLOAD_BUSY);
            }
            state.status = DownloadStatus::Queued;
            state.bytes_done = 0;
            state.bytes_total = 0;
            state.speed_bps = 0;
            state.error = None;
            Ok(())
        })?;
        self.send_control(TaskControl::Run);
        Ok(self.view())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskRecord {
    id: String,
    file_id: String,
    file_name: String,
    destination: String,
    status: DownloadStatus,
    bytes_done: u64,
    bytes_total: u64,
    created_at: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskFile {
    version: u32,
    tasks: Vec<TaskRecord>,
}

fn restore_task(record: TaskRecord, scope: Option<&str>) -> Option<Arc<DownloadTask>> {
    if !valid_file_id(&record.file_id) {
        return None;
    }
    let (destination_name, temp_dir, temp_path) = task_layout(&record.destination, scope).ok()?;
    let status = match record.status {
        DownloadStatus::Queued | DownloadStatus::Downloading => DownloadStatus::Queued,
        DownloadStatus::Paused => DownloadStatus::Paused,
        terminal => terminal,
    };
    let file_name = if record.file_name.trim().is_empty() {
        destination_name
    } else {
        record.file_name
    };
    let mut bytes_done = record.bytes_done;
    if matches!(status, DownloadStatus::Queued | DownloadStatus::Paused) {
        // 分片长度比记录里的进度更可信：进程被强杀时最后几个进度事件可能没写盘。
        bytes_done = std::fs::metadata(&temp_path)
            .map(|metadata| metadata.len())
            .unwrap_or(bytes_done);
    }
    if record.bytes_total > 0 {
        bytes_done = bytes_done.min(record.bytes_total);
    }
    let task = DownloadTask::new(
        record.id,
        record.file_id,
        record.destination,
        temp_dir,
        temp_path,
        record.created_at,
        TaskState {
            status,
            removed: false,
            file_name,
            bytes_done,
            bytes_total: record.bytes_total,
            speed_bps: 0,
            error: None,
        },
    );
    if status == DownloadStatus::Paused {
        task.send_control(TaskControl::Pause);
    }
    Some(Arc::new(task))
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

fn save_task_records(directory: &Path, records: Vec<TaskRecord>) -> Result<(), CoreError> {
    write_json_atomic(
        directory,
        TASKS_FILE,
        TASKS_TEMP_FILE,
        &TaskFile {
            version: TASKS_VERSION,
            tasks: records,
        },
    )
    .map_err(|_| CoreError::TASK_STORAGE)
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

struct ManagerInner {
    auth: Arc<AuthManager>,
    http: HttpClient,
    tasks: RwLock<HashMap<String, Arc<DownloadTask>>>,
    slots: Arc<SlotGate>,
    rate: RateGate,
    sink: DownloadSink,
    task_directory: PathBuf,
    persist_lock: AsyncMutex<()>,
}

impl ManagerInner {
    /// 记录文件只含恢复所需的本地元数据；串行写入避免多个 worker 同时改同一临时文件。
    async fn persist(&self) -> Result<(), CoreError> {
        let _guard = self.persist_lock.lock().await;
        let mut records: Vec<TaskRecord> = {
            let tasks = self.tasks.read().await;
            tasks.values().map(|task| task.record()).collect()
        };
        records.sort_by_key(|record| record.created_at);
        prune_task_records(&mut records);
        save_task_records(&self.task_directory, records)
    }
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<ManagerInner>,
}

impl DownloadManager {
    pub fn new(
        auth: Arc<AuthManager>,
        http: HttpClient,
        sink: DownloadSink,
        data_directory: PathBuf,
        limits: DownloadLimits,
    ) -> Self {
        let task_directory = data_directory.join(TASKS_DIRECTORY);
        let mut tasks: HashMap<String, Arc<DownloadTask>> = HashMap::new();
        let mut reserved_destinations = HashSet::new();
        for record in load_task_records(&task_directory) {
            if tasks.contains_key(&record.id) {
                continue;
            }
            let Some(task) = restore_task(record, auth.task_scope()) else {
                continue;
            };
            let conflicts = !task.status().is_terminal()
                && !reserved_destinations.insert(task.destination.clone());
            if conflicts {
                // 旧记录可能没有目标冲突校验；保留任务可见，但不让两个任务共用同一分片文件。
                task.with_state(|state| {
                    state.status = DownloadStatus::Failed;
                });
            }
            tasks.insert(task.id().to_owned(), task);
        }
        Self {
            inner: Arc::new(ManagerInner {
                auth,
                http,
                tasks: RwLock::new(tasks),
                slots: SlotGate::new(limits.clone()),
                rate: RateGate::new(limits),
                sink,
                task_directory,
                persist_lock: AsyncMutex::new(()),
            }),
        }
    }

    pub async fn enqueue(
        &self,
        file_id: &str,
        destination: &str,
    ) -> Result<DownloadTaskView, CoreError> {
        let task = validate_inputs(file_id, destination, self.inner.auth.task_scope())?;
        {
            let mut tasks = self.inner.tasks.write().await;
            let conflict = tasks.values().any(|existing| {
                existing.destination == task.destination && !existing.status().is_terminal()
            });
            if conflict {
                return Err(CoreError::TASK_CONFLICT);
            }
            tasks.insert(task.id().to_owned(), task.clone());
        }
        if let Err(error) = self.inner.persist().await {
            self.inner.tasks.write().await.remove(task.id());
            // 落盘失败时把刚插入的记录再撤掉，避免重启后恢复一个已被拒绝的任务。
            let _ = self.inner.persist().await;
            return Err(error);
        }
        self.spawn_worker(task.clone());

        Ok(task.view())
    }

    /// 批量入队一次落盘；无效项与目标冲突逐项返回，不阻断其他项。
    pub async fn enqueue_batch(
        &self,
        destination_directory: &str,
        items: Vec<BatchDownloadItem>,
    ) -> Result<Vec<BatchDownloadOutcome>, CoreError> {
        if items.is_empty() {
            return Err(CoreError::INVALID_QUERY);
        }
        if items.len() > MAX_BATCH_FILES {
            return Err(CoreError::BATCH_TOO_LARGE);
        }
        let root = canonical_directory(destination_directory).await?;
        let mut prepared = Vec::with_capacity(items.len());
        for item in items {
            let relative_path = item.relative_path.clone();
            match prepare_batch_item(&root, item, self.inner.auth.task_scope()).await {
                Ok(task) => prepared.push((relative_path, Ok(task))),
                Err(error) => prepared.push((relative_path, Err(error))),
            }
        }

        let mut outcomes = Vec::with_capacity(prepared.len());
        let mut inserted = Vec::new();
        {
            let mut tasks = self.inner.tasks.write().await;
            let mut reserved = HashSet::new();
            for (relative_path, result) in prepared {
                let task = match result {
                    Ok(task) => task,
                    Err(error) => {
                        outcomes.push(BatchDownloadOutcome {
                            relative_path,
                            task: None,
                            error: Some(error),
                        });
                        continue;
                    }
                };
                if reserved.contains(&task.destination)
                    || tasks.values().any(|existing| {
                        existing.destination == task.destination && !existing.status().is_terminal()
                    })
                {
                    outcomes.push(BatchDownloadOutcome {
                        relative_path,
                        task: None,
                        error: Some(CoreError::TASK_CONFLICT),
                    });
                    continue;
                }
                reserved.insert(task.destination.clone());
                tasks.insert(task.id().to_owned(), task.clone());
                outcomes.push(BatchDownloadOutcome {
                    relative_path,
                    task: Some(task.view()),
                    error: None,
                });
                inserted.push(task);
            }
        }

        if inserted.is_empty() {
            return Ok(outcomes);
        }
        if let Err(error) = self.inner.persist().await {
            let ids: HashSet<&str> = inserted.iter().map(|task| task.id()).collect();
            self.inner
                .tasks
                .write()
                .await
                .retain(|id, _| !ids.contains(id.as_str()));
            let _ = self.inner.persist().await;
            return Err(error);
        }
        for task in inserted {
            self.spawn_worker(task);
        }
        Ok(outcomes)
    }

    pub async fn cancel(&self, task_id: &str) -> Result<DownloadTaskView, CoreError> {
        let task = self.task(task_id).await?;
        let view = task.cancel_user(&self.inner.sink);
        if view.status == DownloadStatus::Cancelled {
            // worker 正在运行时由它在退出路径清理；没有 worker 时在这里同步清理，避免取消的暂停任务残留分片。
            if let Ok(_guard) = task.worker_lock.try_lock() {
                remove_temp_file(&task).await;
            }
        }
        // 取消已经生效，记录写入失败不能把状态回滚成可自动恢复的任务。
        let _ = self.inner.persist().await;
        Ok(view)
    }

    pub async fn pause(&self, task_id: &str) -> Result<DownloadTaskView, CoreError> {
        let task = self.task(task_id).await?;
        let view = task.pause_user(&self.inner.sink);
        let _ = self.inner.persist().await;
        Ok(view)
    }

    pub async fn resume(&self, task_id: &str) -> Result<DownloadTaskView, CoreError> {
        let task = self.task(task_id).await?;
        let view = task.resume_user()?;
        let _ = self.inner.persist().await;
        // 旧 worker 可能仍在收尾；新 worker 会等 worker_lock，再由当前状态决定是否继续。
        self.spawn_worker(task);
        Ok(view)
    }

    pub async fn retry(&self, task_id: &str) -> Result<DownloadTaskView, CoreError> {
        let task = self.task(task_id).await?;
        // 旧 worker 仍在收尾时拒绝重试，避免同一个分片出现两个写入者。
        let guard = task
            .worker_lock
            .try_lock()
            .map_err(|_| CoreError::DOWNLOAD_BUSY)?;
        if self.inner.tasks.read().await.values().any(|other| {
            other.id != task.id
                && other.destination == task.destination
                && !other.status().is_terminal()
        }) {
            return Err(CoreError::TASK_CONFLICT);
        }
        let view = task.reset_for_retry()?;
        drop(guard);
        let _ = self.inner.persist().await;
        self.spawn_worker(task);

        Ok(view)
    }

    pub async fn snapshot(&self) -> Vec<DownloadTaskView> {
        let mut tasks: Vec<Arc<DownloadTask>> =
            self.inner.tasks.read().await.values().cloned().collect();
        tasks.sort_by_key(|task| task.created_at);
        tasks.iter().map(|task| task.view()).collect()
    }

    pub async fn remove_tasks(
        &self,
        task_ids: &[String],
        delete_file: bool,
    ) -> Result<Vec<String>, CoreError> {
        if task_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut removed = Vec::new();
        {
            let mut tasks = self.inner.tasks.write().await;
            for id in task_ids {
                if let Some(task) = tasks.remove(id) {
                    removed.push((id.clone(), task));
                }
            }
        }
        let mut removed_ids = Vec::with_capacity(removed.len());
        for (id, task) in removed {
            removed_ids.push(id);
            let (was_completed, cancel) = task.with_state(|state| {
                let was_completed = state.status == DownloadStatus::Completed;
                let cancel = !state.status.is_terminal();
                state.removed = true;
                if cancel {
                    state.status = DownloadStatus::Cancelled;
                    state.speed_bps = 0;
                }
                (was_completed, cancel)
            });
            if cancel {
                task.send_control(TaskControl::Cancel);
            }
            let _guard = task.worker_lock.lock().await;
            remove_temp_file(&task).await;
            if delete_file
                && was_completed
                && let Ok(meta) = fs::symlink_metadata(&task.destination).await
                && !meta.file_type().is_symlink()
                && meta.is_file()
            {
                let _ = fs::remove_file(&task.destination).await;
            }
        }
        if !removed_ids.is_empty() {
            self.inner.persist().await?;
        }
        Ok(removed_ids)
    }

    pub async fn clear_completed(&self) -> Result<Vec<String>, CoreError> {
        let removed_ids = {
            let mut tasks = self.inner.tasks.write().await;
            let ids: Vec<String> = tasks
                .iter()
                .filter(|(_, task)| task.status() == DownloadStatus::Completed)
                .map(|(id, _)| id.clone())
                .collect();
            for id in &ids {
                tasks.remove(id);
            }
            ids
        };
        if !removed_ids.is_empty() {
            self.inner.persist().await?;
        }
        Ok(removed_ids)
    }

    pub async fn pause_all(&self) -> Result<Vec<DownloadTaskView>, CoreError> {
        let mut tasks: Vec<Arc<DownloadTask>> = {
            let tasks = self.inner.tasks.read().await;
            tasks
                .values()
                .filter(|task| {
                    matches!(
                        task.status(),
                        DownloadStatus::Queued | DownloadStatus::Downloading
                    )
                })
                .cloned()
                .collect()
        };
        tasks.sort_by_key(|task| task.created_at);
        let mut views = Vec::new();
        for task in tasks {
            let view = task.pause_user(&self.inner.sink);
            if view.status == DownloadStatus::Paused {
                views.push(view);
            }
        }
        if !views.is_empty() {
            self.inner.persist().await?;
        }
        Ok(views)
    }

    pub async fn start_all(&self) -> Result<Vec<DownloadTaskView>, CoreError> {
        let mut tasks: Vec<Arc<DownloadTask>> =
            self.inner.tasks.read().await.values().cloned().collect();
        tasks.sort_by_key(|task| task.created_at);
        let mut started = Vec::new();
        let mut claimed = HashSet::new();
        for task in tasks {
            let status = task.status();
            if !matches!(
                status,
                DownloadStatus::Paused | DownloadStatus::Failed | DownloadStatus::Cancelled
            ) {
                continue;
            }
            let occupied = claimed.contains(&task.destination)
                || self.inner.tasks.read().await.values().any(|other| {
                    other.id != task.id
                        && other.destination == task.destination
                        && !other.status().is_terminal()
                });
            if occupied {
                continue;
            }
            if status == DownloadStatus::Paused
                && let Ok(view) = task.resume_user()
            {
                claimed.insert(task.destination.clone());
                self.spawn_worker(task);
                started.push(view);
            } else if matches!(status, DownloadStatus::Failed | DownloadStatus::Cancelled)
                && let Ok(guard) = task.worker_lock.try_lock()
                && let Ok(view) = task.reset_for_retry()
            {
                drop(guard);
                claimed.insert(task.destination.clone());
                self.spawn_worker(task.clone());
                started.push(view);
            }
        }
        if !started.is_empty() {
            self.inner.persist().await?;
        }
        Ok(started)
    }

    /// 恢复上次退出时未完成的任务；是否已登录由 worker 在取 token 时判定。
    pub async fn resume_pending(&self) {
        let mut pending: Vec<Arc<DownloadTask>> = self
            .inner
            .tasks
            .read()
            .await
            .values()
            .filter(|task| task.status() == DownloadStatus::Queued)
            .cloned()
            .collect();
        pending.sort_by_key(|task| task.created_at);
        for task in pending {
            self.spawn_worker(task);
        }
    }

    async fn task(&self, task_id: &str) -> Result<Arc<DownloadTask>, CoreError> {
        self.inner
            .tasks
            .read()
            .await
            .get(task_id)
            .cloned()
            .ok_or(CoreError::TASK_UNKNOWN)
    }

    fn spawn_worker(&self, task: Arc<DownloadTask>) {
        let inner = self.inner.clone();
        tokio::spawn(run_download_job(inner, task));
    }
}

fn valid_file_id(file_id: &str) -> bool {
    !file_id.is_empty() && file_id.bytes().all(|byte| byte.is_ascii_digit())
}

fn task_layout(
    destination: &str,
    scope: Option<&str>,
) -> Result<(String, PathBuf, PathBuf), CoreError> {
    let destination_path = Path::new(destination);
    let Some(file_name) = destination_path.file_name().and_then(|name| name.to_str()) else {
        return Err(CoreError::SAVE_PATH_INVALID);
    };
    if destination.is_empty()
        || destination.ends_with(std::path::MAIN_SEPARATOR)
        || !destination_path.is_absolute()
        || file_name.is_empty()
        || file_name.ends_with(PART_SUFFIX)
    {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    let parent = destination_path
        .parent()
        .ok_or(CoreError::SAVE_PATH_INVALID)?;
    let mut temp_dir = parent.join(TEMP_DIR_NAME);
    if let Some(scope) = scope {
        temp_dir.push(scope);
    }
    let temp_path = temp_dir.join(format!("{file_name}{PART_SUFFIX}"));
    Ok((file_name.to_owned(), temp_dir, temp_path))
}

fn validate_inputs(
    file_id: &str,
    destination: &str,
    scope: Option<&str>,
) -> Result<Arc<DownloadTask>, CoreError> {
    if !valid_file_id(file_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let (file_name, temp_dir, temp_path) = task_layout(destination, scope)?;
    Ok(Arc::new(DownloadTask::queued(
        file_id.to_owned(),
        destination.to_owned(),
        file_name,
        temp_dir,
        temp_path,
    )))
}

async fn canonical_directory(directory: &str) -> Result<PathBuf, CoreError> {
    let path = Path::new(directory);
    if directory.is_empty() || !path.is_absolute() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    let canonical = fs::canonicalize(path)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?;
    let metadata = fs::metadata(&canonical)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?;
    if !metadata.is_dir() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    Ok(canonical)
}

/// 批量相对路径只允许普通路径段；拒绝对路径、`.`、`..`、空段、反斜杠与超长名称。
fn relative_components(relative: &str) -> Result<Vec<&str>, CoreError> {
    if relative.is_empty()
        || relative.len() > 4096
        || relative.starts_with('/')
        || relative.contains('\\')
        || relative.split('/').any(str::is_empty)
    {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    let mut names = Vec::new();
    for component in Path::new(relative).components() {
        let Component::Normal(name) = component else {
            return Err(CoreError::SAVE_PATH_INVALID);
        };
        let Some(name) = name.to_str() else {
            return Err(CoreError::SAVE_PATH_INVALID);
        };
        if name.is_empty() || name == "." || name == ".." || name.len() > 255 {
            return Err(CoreError::SAVE_PATH_INVALID);
        }
        names.push(name);
    }
    if names.is_empty() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    Ok(names)
}

/// 目标根目录由用户选择；已有的中间目录若是指向别处的符号链接则拒绝，防止拼接路径逃逸。
async fn ensure_parent_chain(root: &Path, names: &[&str]) -> Result<(), CoreError> {
    let Some((_, parents)) = names.split_last() else {
        return Err(CoreError::SAVE_PATH_INVALID);
    };
    let mut current = root.to_path_buf();
    for name in parents {
        current.push(name);
        match fs::symlink_metadata(&current).await {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(CoreError::SAVE_PATH_INVALID);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err(CoreError::SAVE_PATH_INVALID),
        }
    }
    Ok(())
}

async fn prepare_batch_item(
    root: &Path,
    item: BatchDownloadItem,
    scope: Option<&str>,
) -> Result<Arc<DownloadTask>, CoreError> {
    let names = relative_components(&item.relative_path)?;
    ensure_parent_chain(root, &names).await?;
    let mut destination = root.to_path_buf();
    for name in names {
        destination.push(name);
    }
    let destination = destination
        .to_str()
        .ok_or(CoreError::SAVE_PATH_INVALID)?
        .to_owned();
    validate_inputs(&item.file_id, &destination, scope)
}

async fn run_download_job(inner: Arc<ManagerInner>, task: Arc<DownloadTask>) {
    // 同一任务的分片只有一个写入者：暂停收尾与继续启动之间必须串行。
    let _worker_guard = task.worker_lock.lock().await;
    let mut control_rx = task.subscribe_control();
    let _ = control_rx.borrow_and_update();

    async {
        let task = &task;
        let inner = &inner;
        if task.control() == TaskControl::Cancel || task.status() != DownloadStatus::Queued {
            return;
        }

        // 排队等待并发槽时也要响应暂停/取消，否则暂停的排队任务仍会启动。
        let _slot = loop {
            if task.status() != DownloadStatus::Queued {
                // 可能刚被槽位释放唤醒；把这次唤醒转交给下一个等待者。
                inner.slots.wake_one();
                return;
            }
            tokio::select! {
                slot = inner.slots.acquire() => break slot,
                changed = control_rx.changed() => {
                    if changed.is_err() {
                        inner.slots.wake_one();
                        return;
                    }
                    let control = *control_rx.borrow_and_update();
                    match control {
                        TaskControl::Pause | TaskControl::Cancel => {
                            inner.slots.wake_one();
                            return;
                        }
                        TaskControl::Run => {}
                    }
                }
            }
        };

        if task.status() != DownloadStatus::Queued {
            return;
        }
        let access_token = match inner.auth.access_token().await {
            Ok(access_token) => access_token,
            Err(error) => {
                let _ = fail_task(task, error, &inner.sink);
                return;
            }
        };
        if task.status() != DownloadStatus::Queued {
            // 取 token 期间被暂停/取消；旧 worker 直接退出，继续命令会另起 worker。
            return;
        }
        if let Err(error) =
            run_download_task(&inner.http, &inner.rate, &access_token, task, &inner.sink).await
        {
            // 流读取、落盘等路径可能直接返回错误；这里兜底，避免任务永远停在下载中。
            let _ = fail_task(task, error, &inner.sink);
        }
    }
    .await;

    if task.control() == TaskControl::Cancel || task.status() == DownloadStatus::Cancelled {
        remove_temp_file(&task).await;
    }
    // 终态、暂停与失败信息需要跨重启保留；后台写入失败不回滚已经展示给用户的状态。
    let _ = inner.persist().await;
}

fn fail_task(task: &DownloadTask, error: CoreError, sink: &DownloadSink) -> CoreError {
    task.fail(error, sink);
    error
}

async fn remove_temp_file(task: &DownloadTask) {
    let _ = fs::remove_file(&task.temp_path).await;
}

async fn flush_and_sync(file: &mut fs::File) -> Result<(), CoreError> {
    file.flush().await.map_err(|_| CoreError::LOCAL_FILE)?;
    file.sync_all().await.map_err(|_| CoreError::LOCAL_FILE)
}

async fn run_download_task(
    http: &HttpClient,
    rate: &RateGate,
    access_token: &str,
    task: &DownloadTask,
    sink: &DownloadSink,
) -> Result<(), CoreError> {
    task.set_downloading(sink);
    if task.status() != DownloadStatus::Downloading {
        return Ok(());
    }
    let mut control_rx = task.subscribe_control();
    let _ = control_rx.borrow_and_update();

    let source = match get_download_source(http, access_token, task.file_id()).await {
        Ok(source) => source,
        Err(error) => return Err(fail_task(task, error, sink)),
    };
    if task.status() != DownloadStatus::Downloading {
        return Ok(());
    }
    task.set_names_and_total(&source.name, source.size, sink);

    let destination = Path::new(&task.destination);
    if let Err(error) = ensure_target_dir(task, destination).await {
        return Err(fail_task(task, error, sink));
    }
    if fs::try_exists(destination)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?
    {
        // 目标已存在：不覆盖，也不删除临时文件；用户处理后重试可断点续传。
        return Err(fail_task(task, CoreError::TARGET_EXISTS, sink));
    }

    let (mut file, mut hasher, mut done) = match open_target(task, source.size).await {
        Ok(opened) => opened,
        Err(error) => return Err(fail_task(task, error, sink)),
    };
    if task.status() != DownloadStatus::Downloading {
        return Ok(());
    }

    if done != source.size {
        let url = match get_download_url(http, access_token, &source).await {
            Ok(url) => url,
            Err(error) => return Err(fail_task(task, error, sink)),
        };
        if task.status() != DownloadStatus::Downloading {
            return Ok(());
        }
        let mut response = http.open_download_stream(&url, done).await?;
        if !matches!(response.status().as_u16(), 200 | 206) {
            return Err(fail_task(task, CoreError::UPSTREAM_REJECTED, sink));
        }
        if response.status().as_u16() == 200 {
            // 服务端忽略 Range：把已落盘分片作废，从头重下。
            hasher = Sha1::new();
            done = 0;
            file.set_len(0).await.map_err(|_| CoreError::LOCAL_FILE)?;
            file.seek(std::io::SeekFrom::Start(0))
                .await
                .map_err(|_| CoreError::LOCAL_FILE)?;
        }
        let mut speed_window_start = Instant::now();
        let mut speed_window_bytes = 0u64;
        loop {
            tokio::select! {
                changed = control_rx.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    let control = *control_rx.borrow_and_update();
                    match control {
                        TaskControl::Pause => {
                            let _ = flush_and_sync(&mut file).await;
                            drop(response);
                            return Ok(());
                        }
                        TaskControl::Cancel => {
                            drop(response);
                            drop(file);
                            remove_temp_file(task).await;
                            return Ok(());
                        }
                        TaskControl::Run => {
                            if task.status() == DownloadStatus::Queued {
                                task.set_downloading(sink);
                            }
                        }
                    }
                }
                chunk = timeout(CHUNK_STALL_LIMIT, response.chunk()) => {
                    let bytes = match chunk {
                        Ok(Ok(Some(bytes))) => bytes,
                        Ok(Ok(None)) => break,
                        Ok(Err(_)) | Err(_) => {
                            drop(response);
                            drop(file);
                            return Err(fail_task(task, CoreError::NETWORK, sink));
                        }
                    };
                    if done + bytes.len() as u64 > source.size {
                        return Err(fail_task(task, CoreError::DOWNLOAD_INCOMPLETE, sink));
                    }
                    hasher.update(&bytes);
                    file.write_all(&bytes)
                        .await
                        .map_err(|_| CoreError::LOCAL_FILE)?;
                    done += bytes.len() as u64;
                    speed_window_bytes += bytes.len() as u64;
                    if speed_window_start.elapsed() >= PROGRESS_INTERVAL {
                        let elapsed = speed_window_start.elapsed().as_secs_f64();
                        let bps = if elapsed > 0.05 {
                            (speed_window_bytes as f64 / elapsed).round() as u64
                        } else {
                            0
                        };
                        task.set_bytes_and_speed(done, bps);
                        task.emit(sink);
                        speed_window_start = Instant::now();
                        speed_window_bytes = 0;
                    } else {
                        task.set_bytes(done);
                    }
                    tokio::select! {
                        _ = rate.wait(bytes.len()) => {}
                        changed = control_rx.changed() => {
                            if changed.is_err() {
                                return Ok(());
                            }
                            let control = *control_rx.borrow_and_update();
                            match control {
                                TaskControl::Pause => {
                                    let _ = flush_and_sync(&mut file).await;
                                    drop(response);
                                    return Ok(());
                                }
                                TaskControl::Cancel => {
                                    drop(response);
                                    drop(file);
                                    remove_temp_file(task).await;
                                    return Ok(());
                                }
                                TaskControl::Run => {
                                    if task.status() == DownloadStatus::Queued {
                                        task.set_downloading(sink);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    flush_and_sync(&mut file).await?;
    drop(file);
    if task.status() != DownloadStatus::Downloading {
        return Ok(());
    }
    let digest = hasher.finalize();
    if done != source.size {
        return Err(fail_task(task, CoreError::DOWNLOAD_INCOMPLETE, sink));
    }
    if digest.as_slice() != &source.sha1[..] {
        remove_temp_file(task).await;
        return Err(fail_task(task, CoreError::SHA1_MISMATCH, sink));
    }
    if let Err(error) = fs::hard_link(&task.temp_path, destination).await {
        return Err(fail_task(
            task,
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                CoreError::TARGET_EXISTS
            } else {
                CoreError::LOCAL_FILE
            },
            sink,
        ));
    }
    let _ = fs::remove_file(&task.temp_path).await;
    task.complete(done, sink);
    Ok(())
}

async fn ensure_target_dir(task: &DownloadTask, destination: &Path) -> Result<(), CoreError> {
    let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        return Err(CoreError::SAVE_PATH_INVALID);
    };
    // 文件夹递归会带出多级相对目录；父目录缺失时按需创建。
    fs::create_dir_all(parent)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?;
    let parent_meta = fs::metadata(parent)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?;
    if !parent_meta.is_dir() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    fs::create_dir_all(&task.temp_dir)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)
}

/// 打开临时文件并给出起始偏移；存在旧分片时把已落盘字节重建进 SHA-1。
/// 续传不持久化中间摘要：重读分片的一次本地读，换取不落任何中间状态。
async fn open_target(
    task: &DownloadTask,
    expected_size: u64,
) -> Result<(fs::File, Sha1, u64), CoreError> {
    let temp_path = &task.temp_path;
    if !fs::try_exists(temp_path)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?
    {
        let file = fs::File::create(temp_path)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        return Ok((file, Sha1::new(), 0));
    }
    let part_len = fs::metadata(temp_path)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?
        .len();
    if part_len == 0 {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(temp_path)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        return Ok((file, Sha1::new(), 0));
    }
    if part_len > expected_size {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .open(temp_path)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        file.set_len(0).await.map_err(|_| CoreError::LOCAL_FILE)?;
        file.seek(std::io::SeekFrom::Start(0))
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        return Ok((file, Sha1::new(), 0));
    }

    let mut hasher = Sha1::new();
    {
        let mut read_file = fs::File::open(temp_path)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let mut buffer = vec![0u8; READ_BUFFER_CAPACITY];
        let mut checked_bytes = 0u64;
        loop {
            if checked_bytes >= 8 * 1024 * 1024 {
                checked_bytes = 0;
                if task.status() != DownloadStatus::Downloading {
                    return Err(CoreError::CANCELLED);
                }
            }
            let read = read_file
                .read(&mut buffer)
                .await
                .map_err(|_| CoreError::LOCAL_FILE)?;
            if read == 0 {
                break;
            }
            checked_bytes += read as u64;
            hasher.update(&buffer[..read]);
        }
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(temp_path)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    file.seek(std::io::SeekFrom::Start(part_len))
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    Ok((file, hasher, part_len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task() -> Arc<DownloadTask> {
        validate_inputs(
            "12345678901234567890",
            "/tmp/115-free-next-test/记录.txt",
            None,
        )
        .unwrap()
    }

    #[test]
    fn builds_temp_paths_inside_hidden_directory() {
        let task = sample_task();
        assert_eq!(
            task.temp_path,
            PathBuf::from("/tmp/115-free-next-test/.115free-next-download/记录.txt.part")
        );
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert_eq!(
            validate_inputs("12a45", "/tmp/x/file.bin", None).unwrap_err(),
            CoreError::INVALID_QUERY
        );
        assert_eq!(
            validate_inputs("", "/tmp/x/file.bin", None).unwrap_err(),
            CoreError::INVALID_QUERY
        );
        assert_eq!(
            validate_inputs("1", "relative/file.bin", None).unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        assert_eq!(
            validate_inputs("1", "/tmp/x/", None).unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        assert_eq!(
            validate_inputs("1", "/", None).unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        assert_eq!(
            validate_inputs("1", "/tmp/x/fallback.part", None).unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
    }

    #[test]
    fn moves_through_status_lifecycle() {
        let task = sample_task();
        let sink: DownloadSink = Arc::new(|_| {});

        assert_eq!(task.view().status, DownloadStatus::Queued);
        task.pause_user(&sink);
        assert_eq!(task.view().status, DownloadStatus::Paused);
        // 暂停态不能走重试路径，必须先继续或取消。
        assert_eq!(
            task.reset_for_retry().unwrap_err(),
            CoreError::DOWNLOAD_BUSY
        );
        task.resume_user().unwrap();
        assert_eq!(task.view().status, DownloadStatus::Queued);
        task.set_downloading(&sink);
        assert_eq!(task.view().status, DownloadStatus::Downloading);
        task.pause_user(&sink);
        assert_eq!(task.view().status, DownloadStatus::Paused);
        task.cancel_user(&sink);
        assert_eq!(task.view().status, DownloadStatus::Cancelled);
        // 终态再次取消是幂等的。
        assert_eq!(task.cancel_user(&sink).status, DownloadStatus::Cancelled);

        task.reset_for_retry().unwrap();
        assert_eq!(task.view().status, DownloadStatus::Queued);
        task.set_downloading(&sink);
        assert_eq!(
            task.reset_for_retry().unwrap_err(),
            CoreError::DOWNLOAD_BUSY
        );
        task.complete(1024, &sink);
        let view = task.view();
        assert_eq!(view.status, DownloadStatus::Completed);
        assert_eq!(view.bytes_done, 1024);
        // 完成之后的失败与取消都不得改写终态。
        task.fail(CoreError::NETWORK, &sink);
        task.cancel_user(&sink);
        assert_eq!(task.view().status, DownloadStatus::Completed);
    }

    #[test]
    fn pause_and_resume_only_apply_from_matching_states() {
        let task = sample_task();
        let sink: DownloadSink = Arc::new(|_| {});

        task.pause_user(&sink);
        assert_eq!(task.pause_user(&sink).status, DownloadStatus::Paused);
        assert_eq!(task.resume_user().unwrap().status, DownloadStatus::Queued);
        assert_eq!(task.resume_user().unwrap_err(), CoreError::DOWNLOAD_BUSY);
        task.set_downloading(&sink);
        task.complete(1, &sink);
        assert_eq!(task.pause_user(&sink).status, DownloadStatus::Completed);
        assert_eq!(task.resume_user().unwrap_err(), CoreError::DOWNLOAD_BUSY);
    }

    #[test]
    fn views_never_leak_sensitive_source_fields() {
        let task = sample_task();
        task.with_state(|state| {
            state.file_name = "记录.txt".to_owned();
        });
        let serialized = serde_json::to_string(&task.view()).unwrap();
        assert!(!serialized.contains("pick_code"));
        assert!(!serialized.contains("sha"));
        assert!(!serialized.contains("url"));
    }

    fn temporary_directory() -> PathBuf {
        std::env::temp_dir().join(format!("free-next-download-{}", uuid::Uuid::new_v4()))
    }

    fn sample_manager(data_directory: PathBuf) -> DownloadManager {
        let http = HttpClient::new().unwrap();
        let auth = Arc::new(AuthManager::new_test(http.clone(), "123456".to_owned()));
        DownloadManager::new(
            auth,
            http,
            Arc::new(|_| {}),
            data_directory,
            DownloadLimits::new(3, 0),
        )
    }

    fn sample_record(id: &str, status: DownloadStatus) -> TaskRecord {
        TaskRecord {
            id: id.to_owned(),
            file_id: "12345678901234567890".to_owned(),
            file_name: "记录.txt".to_owned(),
            destination: format!("/tmp/115-free-next-test/{id}.txt"),
            status,
            bytes_done: 10,
            bytes_total: 100,
            created_at: 1,
        }
    }

    #[test]
    fn persisted_record_contains_only_recovery_metadata() {
        let task = sample_task();
        task.with_state(|state| {
            state.status = DownloadStatus::Failed;
            state.bytes_done = 42;
            state.bytes_total = 100;
            state.error = Some(CoreError::NETWORK);
        });
        let value = serde_json::to_value(task.record()).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 8);
        for key in [
            "id",
            "fileId",
            "fileName",
            "destination",
            "status",
            "bytesDone",
            "bytesTotal",
            "createdAt",
        ] {
            assert!(object.contains_key(key), "missing {key}");
        }
    }

    #[test]
    fn saves_and_loads_task_records_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let directory = temporary_directory();
        let records = vec![
            sample_record("first", DownloadStatus::Completed),
            sample_record("second", DownloadStatus::Failed),
        ];
        save_task_records(&directory, records.clone()).unwrap();

        assert_eq!(
            std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(directory.join(TASKS_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(load_task_records(&directory), records);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn restores_non_terminal_tasks_as_queued_and_paused() {
        let queued =
            restore_task(sample_record("queued", DownloadStatus::Downloading), None).unwrap();
        assert_eq!(queued.view().status, DownloadStatus::Queued);

        let paused = restore_task(sample_record("paused", DownloadStatus::Paused), None).unwrap();
        assert_eq!(paused.view().status, DownloadStatus::Paused);
        assert_eq!(paused.control(), TaskControl::Pause);

        let completed =
            restore_task(sample_record("done", DownloadStatus::Completed), None).unwrap();
        assert_eq!(completed.view().status, DownloadStatus::Completed);
        assert_eq!(completed.view().bytes_done, 10);
    }

    #[test]
    fn restored_queued_task_reads_partial_progress_from_temp_file() {
        let directory = temporary_directory();
        let destination = directory.join("记录.txt");
        let temp_dir = directory.join(TEMP_DIR_NAME);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(temp_dir.join(format!("记录.txt{PART_SUFFIX}")), b"partial").unwrap();

        let record = TaskRecord {
            destination: destination.to_str().unwrap().to_owned(),
            ..sample_record("partial", DownloadStatus::Downloading)
        };
        let task = restore_task(record, None).unwrap();
        let view = task.view();
        assert_eq!(view.status, DownloadStatus::Queued);
        assert_eq!(view.bytes_done, 7);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn preserves_corrupt_task_file() {
        let directory = temporary_directory();
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(TASKS_FILE), b"{not json").unwrap();

        assert!(load_task_records(&directory).is_empty());
        assert!(!directory.join(TASKS_FILE).exists());
        let preserved: Vec<String> = std::fs::read_dir(&directory)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("tasks.corrupt-"))
            .collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(
            std::fs::read(directory.join(&preserved[0])).unwrap(),
            b"{not json"
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn rehashes_existing_part_before_resuming() {
        let directory = temporary_directory();
        let task =
            validate_inputs("1", directory.join("file.bin").to_str().unwrap(), None).unwrap();
        fs::create_dir_all(&task.temp_dir).await.unwrap();
        fs::write(&task.temp_path, b"partial-data").await.unwrap();

        let (mut file, hasher, done) = open_target(&task, 100).await.unwrap();
        assert_eq!(done, 12);
        assert_eq!(
            hasher.finalize().as_slice(),
            Sha1::digest(b"partial-data").as_slice()
        );
        file.write_all(b"-more").await.unwrap();
        file.flush().await.unwrap();
        drop(file);
        assert_eq!(
            fs::read(&task.temp_path).await.unwrap(),
            b"partial-data-more"
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn rejects_duplicate_active_destination() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let existing = validate_inputs("1", "/tmp/115-free-next-test/same.bin", None).unwrap();
        manager
            .inner
            .tasks
            .write()
            .await
            .insert(existing.id.clone(), existing);

        assert_eq!(
            manager
                .enqueue("2", "/tmp/115-free-next-test/same.bin")
                .await
                .unwrap_err(),
            CoreError::TASK_CONFLICT
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn restores_tasks_and_marks_duplicate_destinations() {
        let directory = temporary_directory();
        let mut first = sample_record("first", DownloadStatus::Downloading);
        first.destination = "/tmp/115-free-next-test/same.txt".to_owned();
        let mut second = sample_record("second", DownloadStatus::Queued);
        second.destination = first.destination.clone();
        second.created_at = 2;
        save_task_records(&directory.join(TASKS_DIRECTORY), vec![first, second]).unwrap();

        let manager = sample_manager(directory.clone());
        let views = manager.snapshot().await;
        assert_eq!(views.len(), 2);
        assert_eq!(views[0].id, "first");
        assert_eq!(views[0].status, DownloadStatus::Queued);
        assert_eq!(views[1].id, "second");
        assert_eq!(views[1].status, DownloadStatus::Failed);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn persists_terminal_state_for_next_start() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let task = validate_inputs("1", "/tmp/115-free-next-test/persisted.bin", None).unwrap();
        task.with_state(|state| {
            state.status = DownloadStatus::Completed;
            state.bytes_done = 100;
            state.bytes_total = 100;
        });
        manager
            .inner
            .tasks
            .write()
            .await
            .insert(task.id.clone(), task);
        manager.inner.persist().await.unwrap();

        let restored = sample_manager(directory.clone());
        let views = restored.snapshot().await;
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].status, DownloadStatus::Completed);
        assert_eq!(views[0].bytes_done, 100);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn restores_partial_progress_after_restart() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let task =
            validate_inputs("1", directory.join("file.bin").to_str().unwrap(), None).unwrap();
        fs::create_dir_all(&task.temp_dir).await.unwrap();
        fs::write(&task.temp_path, b"partial").await.unwrap();
        task.set_bytes(7);
        manager
            .inner
            .tasks
            .write()
            .await
            .insert(task.id.clone(), task);
        manager.inner.persist().await.unwrap();
        drop(manager);

        let restarted = sample_manager(directory.clone());
        let views = restarted.snapshot().await;
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].status, DownloadStatus::Queued);
        assert_eq!(views[0].bytes_done, 7);
        drop(restarted);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn restores_paused_task_with_partial_progress() {
        let directory = temporary_directory();
        let destination = directory.join("paused.bin");
        let temp_dir = directory.join(TEMP_DIR_NAME);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(temp_dir.join(format!("paused.bin{PART_SUFFIX}")), b"paused").unwrap();
        let record = TaskRecord {
            destination: destination.to_str().unwrap().to_owned(),
            ..sample_record("paused", DownloadStatus::Paused)
        };
        save_task_records(&directory.join(TASKS_DIRECTORY), vec![record]).unwrap();

        let manager = sample_manager(directory.clone());
        let views = manager.snapshot().await;
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].status, DownloadStatus::Paused);
        assert_eq!(views[0].bytes_done, 6);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn rejects_path_traversal_in_batch_items() {
        assert_eq!(
            relative_components("资料/记录.txt").unwrap(),
            vec!["资料", "记录.txt"]
        );
        for relative in [
            "",
            ".",
            "..",
            "../outside.txt",
            "资料/../../outside.txt",
            "/tmp/outside.txt",
            "资料//记录.txt",
            "资料/",
            "资料\\记录.txt",
        ] {
            assert_eq!(
                relative_components(relative),
                Err(CoreError::SAVE_PATH_INVALID),
                "unexpectedly accepted {relative}"
            );
        }
        assert_eq!(
            relative_components(&"a".repeat(256)),
            Err(CoreError::SAVE_PATH_INVALID)
        );
    }

    #[test]
    fn concurrency_limit_updates_for_waiting_tasks() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let limits = DownloadLimits::new(1, 0);
            let gate = SlotGate::new(limits.clone());
            let first = gate.acquire().await;
            let (sender, mut receiver) = tokio::sync::oneshot::channel();
            let waiting_gate = gate.clone();
            let waiter = tokio::spawn(async move {
                let _slot = waiting_gate.acquire().await;
                let _ = sender.send(());
            });

            assert!(
                timeout(Duration::from_millis(100), &mut receiver)
                    .await
                    .is_err()
            );
            limits.update(2, 0);
            timeout(Duration::from_secs(1), &mut receiver)
                .await
                .unwrap()
                .unwrap();
            drop(first);
            waiter.await.unwrap();
        });
    }

    #[tokio::test]
    async fn rejects_symlinked_batch_parents() {
        let directory = temporary_directory();
        let root = directory.join("root");
        let outside = directory.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();

        let error = prepare_batch_item(
            &root,
            BatchDownloadItem {
                file_id: "123".to_owned(),
                relative_path: "link/file.txt".to_owned(),
            },
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error, CoreError::SAVE_PATH_INVALID);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn batch_reports_per_item_path_errors_without_enqueuing() {
        let directory = temporary_directory();
        std::fs::create_dir_all(&directory).unwrap();
        let manager = sample_manager(directory.clone());
        let outcomes = manager
            .enqueue_batch(
                directory.to_str().unwrap(),
                vec![
                    BatchDownloadItem {
                        file_id: "1".to_owned(),
                        relative_path: "../outside.txt".to_owned(),
                    },
                    BatchDownloadItem {
                        file_id: "2".to_owned(),
                        relative_path: "/tmp/outside.txt".to_owned(),
                    },
                ],
            )
            .await
            .unwrap();

        assert_eq!(outcomes.len(), 2);
        for outcome in outcomes {
            assert!(outcome.task.is_none());
            assert_eq!(outcome.error, Some(CoreError::SAVE_PATH_INVALID));
        }
        assert!(manager.snapshot().await.is_empty());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn updates_shared_download_limits() {
        let limits = DownloadLimits::new(1, 0);
        limits.update(5, 128);
        assert_eq!(limits.concurrency(), 5);
        assert_eq!(limits.rate_limit_bps(), 128 * 1024);
    }

    #[tokio::test]
    async fn remove_tasks_respects_delete_file_and_skips_symlinks() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let directory = temporary_directory();
        let events = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&events);
        let sink: DownloadSink = Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let http = HttpClient::new().unwrap();
        let auth = Arc::new(AuthManager::new_test(http.clone(), "123456".to_owned()));
        let manager = DownloadManager::new(
            auth,
            http,
            sink.clone(),
            directory.clone(),
            DownloadLimits::new(3, 0),
        );
        let kept_path = directory.join("kept.txt");
        let deleted_path = directory.join("deleted.txt");
        let target_path = directory.join("target.txt");
        let link_path = directory.join("link.txt");
        let failed_path = directory.join("failed.txt");
        std::fs::write(&kept_path, b"keep").unwrap();
        std::fs::write(&deleted_path, b"delete").unwrap();
        std::fs::write(&target_path, b"target").unwrap();
        std::fs::write(&failed_path, b"failed").unwrap();
        std::os::unix::fs::symlink(&target_path, &link_path).unwrap();

        let kept = validate_inputs("1", kept_path.to_str().unwrap(), None).unwrap();
        let deleted = validate_inputs("2", deleted_path.to_str().unwrap(), None).unwrap();
        let link = validate_inputs("3", link_path.to_str().unwrap(), None).unwrap();
        let failed = validate_inputs("4", failed_path.to_str().unwrap(), None).unwrap();
        deleted.with_state(|state| state.status = DownloadStatus::Completed);
        link.with_state(|state| state.status = DownloadStatus::Completed);
        failed.with_state(|state| state.status = DownloadStatus::Failed);
        let kept_id = kept.id().to_owned();
        let deleted_id = deleted.id().to_owned();
        let link_id = link.id().to_owned();
        let failed_id = failed.id().to_owned();
        {
            let mut tasks = manager.inner.tasks.write().await;
            tasks.insert(kept_id.clone(), kept.clone());
            tasks.insert(deleted_id.clone(), deleted.clone());
            tasks.insert(link_id.clone(), link.clone());
            tasks.insert(failed_id.clone(), failed.clone());
        }

        assert!(manager.remove_tasks(&[], true).await.unwrap().is_empty());
        assert_eq!(
            manager
                .remove_tasks(std::slice::from_ref(&kept_id), false)
                .await
                .unwrap(),
            vec![kept_id]
        );
        assert!(kept_path.is_file());

        assert_eq!(
            manager
                .remove_tasks(
                    &[
                        deleted_id.clone(),
                        link_id.clone(),
                        failed_id.clone(),
                        "missing".to_owned(),
                    ],
                    true,
                )
                .await
                .unwrap(),
            vec![deleted_id, link_id, failed_id]
        );
        assert!(!deleted_path.exists());
        assert!(
            link_path
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read(&target_path).unwrap(), b"target");
        assert!(failed_path.is_file());
        assert!(manager.snapshot().await.is_empty());
        kept.emit(&sink);
        deleted.emit(&sink);
        failed.emit(&sink);
        assert_eq!(events.load(Ordering::SeqCst), 0);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn retry_rejects_active_task_on_same_destination() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let path = directory.join("same.txt");
        let failed = validate_inputs("1", path.to_str().unwrap(), None).unwrap();
        let active = validate_inputs("2", path.to_str().unwrap(), None).unwrap();
        failed.with_state(|state| state.status = DownloadStatus::Failed);
        let failed_id = failed.id().to_owned();
        {
            let mut tasks = manager.inner.tasks.write().await;
            tasks.insert(failed.id().to_owned(), failed);
            tasks.insert(active.id().to_owned(), active);
        }

        assert_eq!(
            manager.retry(&failed_id).await.unwrap_err(),
            CoreError::TASK_CONFLICT
        );
        assert_eq!(
            manager.task(&failed_id).await.unwrap().status(),
            DownloadStatus::Failed
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn clear_completed_removes_only_completed_and_keeps_files() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let done_path = directory.join("done.txt");
        let failed_path = directory.join("failed.txt");
        std::fs::write(&done_path, b"done").unwrap();
        std::fs::write(&failed_path, b"failed").unwrap();
        let done = validate_inputs("1", done_path.to_str().unwrap(), None).unwrap();
        let failed = validate_inputs("2", failed_path.to_str().unwrap(), None).unwrap();
        done.with_state(|state| state.status = DownloadStatus::Completed);
        failed.with_state(|state| state.status = DownloadStatus::Failed);
        let done_id = done.id().to_owned();
        let failed_id = failed.id().to_owned();
        {
            let mut tasks = manager.inner.tasks.write().await;
            tasks.insert(done_id.clone(), done);
            tasks.insert(failed_id.clone(), failed);
        }

        assert_eq!(
            manager.clear_completed().await.unwrap(),
            vec![done_id.clone()]
        );
        assert!(done_path.is_file());
        assert!(failed_path.is_file());
        let snapshot = manager.snapshot().await;
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].id, failed_id);
        assert_eq!(snapshot[0].status, DownloadStatus::Failed);
        assert!(manager.clear_completed().await.unwrap().is_empty());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn pause_all_and_start_all_transition_tasks() {
        let directory = temporary_directory();
        let manager = sample_manager(directory.clone());
        let mut queued =
            validate_inputs("1", directory.join("queued.txt").to_str().unwrap(), None).unwrap();
        let mut downloading = validate_inputs(
            "2",
            directory.join("downloading.txt").to_str().unwrap(),
            None,
        )
        .unwrap();
        let mut paused =
            validate_inputs("3", directory.join("paused.txt").to_str().unwrap(), None).unwrap();
        let mut failed =
            validate_inputs("4", directory.join("failed.txt").to_str().unwrap(), None).unwrap();
        let mut cancelled =
            validate_inputs("5", directory.join("cancelled.txt").to_str().unwrap(), None).unwrap();
        let completed =
            validate_inputs("6", directory.join("completed.txt").to_str().unwrap(), None).unwrap();
        Arc::get_mut(&mut queued).unwrap().created_at = 1;
        Arc::get_mut(&mut downloading).unwrap().created_at = 2;
        Arc::get_mut(&mut paused).unwrap().created_at = 3;
        Arc::get_mut(&mut failed).unwrap().created_at = 4;
        Arc::get_mut(&mut cancelled).unwrap().created_at = 5;
        downloading.with_state(|state| {
            state.status = DownloadStatus::Downloading;
            state.speed_bps = 4096;
        });
        paused.with_state(|state| state.status = DownloadStatus::Paused);
        paused.send_control(TaskControl::Pause);
        failed.with_state(|state| state.status = DownloadStatus::Failed);
        cancelled.with_state(|state| state.status = DownloadStatus::Cancelled);
        completed.with_state(|state| state.status = DownloadStatus::Completed);
        let queued_id = queued.id().to_owned();
        let downloading_id = downloading.id().to_owned();
        let paused_id = paused.id().to_owned();
        let failed_id = failed.id().to_owned();
        let cancelled_id = cancelled.id().to_owned();
        let completed_id = completed.id().to_owned();
        {
            let mut tasks = manager.inner.tasks.write().await;
            for task in [queued, downloading, paused, failed, cancelled, completed] {
                tasks.insert(task.id().to_owned(), task);
            }
        }

        let paused_views = manager.pause_all().await.unwrap();
        assert_eq!(paused_views.len(), 2);
        assert_eq!(paused_views[0].id, queued_id);
        assert_eq!(paused_views[0].created_at, 1);
        assert_eq!(paused_views[1].id, downloading_id);
        assert_eq!(paused_views[1].created_at, 2);
        assert!(
            paused_views
                .iter()
                .all(|view| view.status == DownloadStatus::Paused && view.speed_bps == 0)
        );

        let started = manager.start_all().await.unwrap();
        assert_eq!(
            started
                .iter()
                .map(|view| view.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                queued_id.as_str(),
                downloading_id.as_str(),
                paused_id.as_str(),
                failed_id.as_str(),
                cancelled_id.as_str(),
            ]
        );
        assert!(
            started
                .iter()
                .all(|view| view.status == DownloadStatus::Queued && view.speed_bps == 0)
        );
        let completed_view = manager
            .snapshot()
            .await
            .into_iter()
            .find(|view| view.id == completed_id)
            .unwrap();
        assert_eq!(completed_view.status, DownloadStatus::Completed);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn account_partial_files_cannot_be_reused_by_another_account() {
        let directory = temporary_directory();
        let destination = directory.join("same.bin").to_str().unwrap().to_owned();
        let first = validate_inputs("1", &destination, Some("first")).unwrap();
        let second = validate_inputs("1", &destination, Some("second")).unwrap();
        let legacy = validate_inputs("1", &destination, None).unwrap();
        assert_ne!(first.temp_path, second.temp_path);
        assert_ne!(first.temp_path, legacy.temp_path);
        std::fs::create_dir_all(&first.temp_dir).unwrap();
        std::fs::write(&first.temp_path, b"first-account-partial").unwrap();
        let record = TaskRecord {
            destination,
            bytes_done: 0,
            ..sample_record("second", DownloadStatus::Paused)
        };
        let restored = restore_task(record, Some("second")).unwrap();
        assert_eq!(restored.view().bytes_done, 0);
        assert_eq!(
            std::fs::read(&first.temp_path).unwrap(),
            b"first-account-partial"
        );
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn different_account_gates_share_global_concurrency_and_rate_budget() {
        let limits = DownloadLimits::new(1, 128);
        let first = SlotGate::new(limits.clone());
        let second = SlotGate::new(limits.clone());
        let slot = first.acquire().await;
        assert!(
            timeout(Duration::from_millis(20), second.acquire())
                .await
                .is_err()
        );
        drop(slot);
        let _second_slot = timeout(Duration::from_secs(1), second.acquire())
            .await
            .unwrap();
        let first_rate = RateGate::new(limits.clone());
        let second_rate = RateGate::new(limits);
        first_rate.wait(128 * 1024).await;
        assert!(
            timeout(Duration::from_millis(20), second_rate.wait(1))
                .await
                .is_err()
        );
    }
}

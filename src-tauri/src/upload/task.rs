use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, watch};
use uuid::Uuid;

use crate::clock::now_ms;
use crate::error::CoreError;

use super::oss::uploaded_bytes_from_parts;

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
    pub(super) fn is_running(self) -> bool {
        matches!(self, Self::Hashing | Self::Uploading)
    }

    pub(super) fn is_terminal(self) -> bool {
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

pub(super) const TASKS_DIRECTORY: &str = "uploads";
pub(super) const TASKS_FILE: &str = "tasks.json";
pub(super) const TASKS_TEMP_FILE: &str = ".tasks.json.tmp";
pub(super) const TASKS_VERSION: u32 = 1;
/// 只清理最旧的终态记录，任务文件不会随使用时长无限增长。
pub(super) const MAX_TASK_RECORDS: usize = 200;

/// 上传任务记录：只含恢复与展示所需元数据，不含 pick_code/SHA-1/凭证。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TaskRecord {
    pub(super) id: String,
    pub(super) file_name: String,
    relative_path: String,
    local_path: String,
    target_folder_id: String,
    bytes_total: u64,
    pub(super) status: UploadStatus,
    pub(super) created_at: i64,
    #[serde(default)]
    pub(super) upload_id: Option<String>,
    #[serde(default)]
    pub(super) uploaded_parts: Vec<UploadPart>,
    #[serde(default)]
    pub(super) part_size: Option<u64>,
    #[serde(default)]
    source_mtime_ns: Option<i64>,
}

#[cfg(test)]
type TaskFile = crate::storage::VersionedTaskFile<TaskRecord>;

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

pub(super) struct UploadTask {
    pub(super) id: String,
    pub(super) file_name: String,
    /// 相对拖放根的路径；空串表示直接拖入的文件。
    relative_path: String,
    pub(super) local_path: PathBuf,
    pub(super) target_folder_id: String,
    pub(super) bytes_total: u64,
    pub(super) state: AsyncMutex<UploadTaskState>,
    /// 停止信号在旧 worker 退出前保持置位；继续只入队，由新 worker 重置。
    pub(super) stop: watch::Sender<bool>,
    pub(super) created_at: i64,
}

pub(super) struct UploadTaskState {
    pub(super) status: UploadStatus,
    /// 已移出队列；在途回调不再发事件，避免任务在界面上复活。
    pub(super) removed: bool,
    pub(super) worker_running: bool,
    pub(super) bytes_done: u64,
    pub(super) speed_bps: u64,
    last_speed_at: Option<Instant>,
    last_speed_bytes: u64,
    pub(super) instant: bool,
    pub(super) error: Option<CoreError>,
    /// 非秒传 init 返回的 pick_code；重试时可先 resume。
    pub(super) pick_code: Option<String>,
    /// 分片续传态：OSS upload_id 与已传分片。pick_code/bucket/callback 不落盘，
    /// 重试时经 init+resume 重新取得；upload_id 无 STS 凭证不可单独使用，
    /// 性质等同下载侧的本地 .part 文件。
    pub(super) upload_id: Option<String>,
    pub(super) uploaded_parts: Vec<UploadPart>,
    pub(super) part_size: Option<u64>,
    /// 已确认分片对应文件的完整 mtime；变化说明续传态作废。
    source_mtime_ns: Option<i64>,
}

/// 单个已上传分片（part_number 从 1 起，etag 为 OSS 响应头原值）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct UploadPart {
    pub number: i32,
    pub etag: String,
}

impl UploadTaskState {
    pub(super) fn reset_speed(&mut self) {
        self.speed_bps = 0;
        self.last_speed_at = None;
        self.last_speed_bytes = 0;
    }

    pub(super) fn to_view(&self, task: &UploadTask) -> UploadTaskView {
        UploadTaskView {
            id: task.id.clone(),
            file_name: task.file_name.clone(),
            relative_path: task.relative_path.clone(),
            local_path: task.local_path.to_string_lossy().into_owned(),
            target_folder_id: task.target_folder_id.clone(),
            status: self.status,
            bytes_done: self.bytes_done,
            bytes_total: task.bytes_total,
            speed_bps: self.speed_bps,
            created_at: task.created_at,
            instant: self.instant,
            error: self.error,
        }
    }
}

impl UploadTask {
    pub(super) async fn prepare_source(&self) -> Result<(), CoreError> {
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

    pub(super) async fn run_until_stopped(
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

    pub(super) fn view(&self) -> UploadTaskView {
        // 同步读取需阻塞；任务状态锁持有时间极短。
        if let Ok(state) = self.state.try_lock() {
            return state.to_view(self);
        }
        UploadTaskView {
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
        }
    }

    pub(super) async fn view_async(&self) -> UploadTaskView {
        self.state.lock().await.to_view(self)
    }

    async fn update_and_emit(&self, sink: &UploadSink, mutate: impl FnOnce(&mut UploadTaskState)) {
        let view = {
            let mut state = self.state.lock().await;
            if !state.status.is_running() {
                return;
            }
            mutate(&mut state);
            (!state.removed).then(|| state.to_view(self))
        };
        if let Some(view) = view {
            sink(view);
        }
    }

    pub(super) async fn set_status(&self, sink: &UploadSink, status: UploadStatus) {
        self.update_and_emit(sink, |state| {
            state.status = status;
            if status != UploadStatus::Uploading {
                state.reset_speed();
            } else if state.last_speed_at.is_none() {
                state.last_speed_at = Some(Instant::now());
                state.last_speed_bytes = state.bytes_done;
            }
            if !matches!(status, UploadStatus::Failed) {
                state.error = None;
            }
        })
        .await;
    }

    pub(super) async fn set_progress(
        &self,
        sink: &UploadSink,
        bytes_done: u64,
        status: UploadStatus,
    ) {
        let total = self.bytes_total;
        self.update_and_emit(sink, |state| {
            let bytes_done = bytes_done.min(total);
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
                state.reset_speed();
            }
            state.bytes_done = bytes_done;
            state.status = status;
        })
        .await;
    }

    pub(super) async fn set_failed(&self, sink: &UploadSink, error: CoreError) {
        self.update_and_emit(sink, |state| {
            state.status = UploadStatus::Failed;
            state.reset_speed();
            state.error = Some(error);
        })
        .await;
    }

    pub(super) async fn set_completed(&self, sink: &UploadSink, instant: bool) {
        let total = self.bytes_total;
        self.update_and_emit(sink, |state| {
            state.status = UploadStatus::Completed;
            state.bytes_done = total;
            state.reset_speed();
            state.instant = instant;
            state.error = None;
            // 上传已确认，分片续传态作废。
            state.upload_id = None;
            state.uploaded_parts.clear();
            state.part_size = None;
        })
        .await;
    }

    pub(super) fn is_stopped(&self) -> bool {
        *self.stop.borrow()
    }

    /// 同步读取任务是否终态；状态锁持有时间极短，取不到按进行中处理。
    pub(super) fn is_state_terminal(&self) -> bool {
        self.state
            .try_lock()
            .map(|state| state.status.is_terminal())
            .unwrap_or(false)
    }

    /// 同一本地文件落到同一云端目录视为冲突，避免并发重复上传。
    pub(super) fn conflicts_with(&self, local_path: &str, folder_id: &str) -> bool {
        self.local_path.as_os_str() == local_path && self.target_folder_id == folder_id
    }
}

impl UploadTask {
    pub(super) async fn record(&self) -> TaskRecord {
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
            created_at: self.created_at,
            upload_id: state.upload_id.clone(),
            uploaded_parts: state.uploaded_parts.clone(),
            part_size: state.part_size,
            source_mtime_ns: state.source_mtime_ns,
        }
    }
}

pub(super) fn restore_task(record: TaskRecord) -> Arc<UploadTask> {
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
            upload_id: record.upload_id,
            uploaded_parts: record.uploaded_parts,
            part_size: record.part_size,
            source_mtime_ns: record.source_mtime_ns,
        }),
        stop: watch::channel(status == UploadStatus::Paused).0,
        created_at: record.created_at,
    })
}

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

pub(super) fn prepare_local_file(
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
            upload_id: None,
            uploaded_parts: Vec::new(),
            part_size: None,
            source_mtime_ns: Some(mtime_of(&meta)),
        }),
        stop: watch::channel(false).0,
        created_at: now_ms(),
    }))
}

async fn wait_for_upload_stop(mut stop: watch::Receiver<bool>) {
    while !*stop.borrow_and_update() {
        if stop.changed().await.is_err() {
            break;
        }
    }
}

pub(super) fn ensure_running(task: &UploadTask) -> Result<(), CoreError> {
    if task.is_stopped() {
        Err(CoreError::UPLOAD_CANCELLED)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

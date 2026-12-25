use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, watch};

use crate::clock::now_ms;
use crate::error::CoreError;
use crate::json::is_numeric_id;

pub(crate) const TEMP_DIR_NAME: &str = ".115free-next-download";
pub(crate) const PART_SUFFIX: &str = ".part";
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
    pub(super) fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskControl {
    Run,
    Pause,
    Cancel,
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
pub(super) struct TaskState {
    pub(super) status: DownloadStatus,
    /// 已移出队列；emit 不再把任务送回界面。
    pub(super) removed: bool,
    file_name: String,
    pub(super) bytes_done: u64,
    pub(super) bytes_total: u64,
    pub(super) speed_bps: u64,
    error: Option<CoreError>,
}

#[derive(Debug)]
pub(super) struct DownloadTask {
    pub(super) id: String,
    file_id: String,
    pub(super) destination: String,
    pub(super) temp_dir: PathBuf,
    pub(super) temp_path: PathBuf,
    pub(super) created_at: i64,
    state: Mutex<TaskState>,
    control: watch::Sender<TaskControl>,
    /// 同一任务同一时刻只允许一个 worker 操作分片；继续与重试都靠它串行化。
    pub(super) worker_lock: AsyncMutex<()>,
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

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn file_id(&self) -> &str {
        &self.file_id
    }

    pub(super) fn status(&self) -> DownloadStatus {
        self.with_state(|state| state.status)
    }

    pub(super) fn record(&self) -> TaskRecord {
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

    pub(super) fn control(&self) -> TaskControl {
        *self.control.borrow()
    }

    pub(super) fn subscribe_control(&self) -> watch::Receiver<TaskControl> {
        self.control.subscribe()
    }

    pub(super) fn send_control(&self, control: TaskControl) {
        self.control.send_replace(control);
    }

    pub(super) fn with_state<T>(&self, update: impl FnOnce(&mut TaskState) -> T) -> T {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        update(&mut state)
    }

    pub(super) fn view(&self) -> DownloadTaskView {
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

    pub(super) fn emit(&self, sink: &DownloadSink) {
        if self.with_state(|state| state.removed) {
            return;
        }
        (sink)(&self.view());
    }

    pub(super) fn pause_user(&self, sink: &DownloadSink) -> DownloadTaskView {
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

    pub(super) fn resume_user(&self) -> Result<DownloadTaskView, CoreError> {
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

    pub(super) fn cancel_user(&self, sink: &DownloadSink) -> DownloadTaskView {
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

    pub(super) fn set_downloading(&self, sink: &DownloadSink) {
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

    pub(super) fn set_names_and_total(
        &self,
        file_name: &str,
        bytes_total: u64,
        sink: &DownloadSink,
    ) {
        self.with_state(|state| {
            state.file_name = file_name.to_owned();
            state.bytes_total = bytes_total;
        });
        self.emit(sink);
    }

    pub(super) fn set_bytes(&self, bytes_done: u64) {
        self.with_state(|state| {
            state.bytes_done = bytes_done;
        });
    }

    pub(super) fn set_bytes_and_speed(&self, bytes_done: u64, speed_bps: u64) {
        self.with_state(|state| {
            state.bytes_done = bytes_done;
            state.speed_bps = if state.status == DownloadStatus::Downloading {
                speed_bps
            } else {
                0
            };
        });
    }

    pub(super) fn complete(&self, bytes_done: u64, sink: &DownloadSink) {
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

    pub(super) fn fail(&self, error: CoreError, sink: &DownloadSink) {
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
    pub(super) fn reset_for_retry(&self) -> Result<DownloadTaskView, CoreError> {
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
pub(super) struct TaskRecord {
    pub(super) id: String,
    pub(super) file_id: String,
    pub(super) file_name: String,
    pub(super) destination: String,
    pub(super) status: DownloadStatus,
    pub(super) bytes_done: u64,
    pub(super) bytes_total: u64,
    pub(super) created_at: i64,
}

pub(super) fn restore_task(record: TaskRecord, scope: Option<&str>) -> Option<Arc<DownloadTask>> {
    if !is_numeric_id(&record.file_id) {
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

pub(super) fn task_layout(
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

pub(super) fn validate_inputs(
    file_id: &str,
    destination: &str,
    scope: Option<&str>,
) -> Result<Arc<DownloadTask>, CoreError> {
    if !is_numeric_id(file_id) {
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
}

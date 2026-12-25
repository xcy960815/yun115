//! 单文件云下载引擎：官方取地址、流式落地、SHA-1 校验、原子发布。
//!
//! pick_code、SHA-1 与下载地址只经由 files 模块取得并在本模块内使用，
//! 不进入任务状态、前端事件或错误消息。

mod limits;
mod task;
mod worker;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tokio::fs;
use tokio::sync::{Mutex as AsyncMutex, RwLock};

use crate::auth::AuthManager;
use crate::error::CoreError;
use crate::http::HttpClient;
use crate::storage;

pub use limits::DownloadLimits;
use limits::{RateGate, SlotGate};
pub use task::{
    BatchDownloadItem, BatchDownloadOutcome, DownloadSink, DownloadStatus, DownloadTaskView,
};
use task::{DownloadTask, TaskControl, TaskRecord, restore_task, validate_inputs};
pub(crate) use task::{PART_SUFFIX, TEMP_DIR_NAME};
use worker::{canonical_directory, prepare_batch_item, remove_temp_file, run_download_job};

const TASKS_DIRECTORY: &str = "downloads";
const TASKS_FILE: &str = "tasks.json";
const TASKS_TEMP_FILE: &str = ".tasks.json.tmp";
const TASKS_VERSION: u32 = 1;
const MAX_BATCH_FILES: usize = 500;
/// 只清理最旧的终态记录，任务文件不会随使用时长无限增长。
const MAX_TASK_RECORDS: usize = 200;

pub(super) struct ManagerInner {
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
        storage::prune_task_records(&mut records, MAX_TASK_RECORDS, |record| {
            record.status.is_terminal()
        });
        storage::save_task_records(
            &self.task_directory,
            TASKS_FILE,
            TASKS_TEMP_FILE,
            TASKS_VERSION,
            records,
        )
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
        for record in
            storage::load_task_records::<TaskRecord>(&task_directory, TASKS_FILE, TASKS_VERSION)
        {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn saves_and_loads_task_records_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let directory = temporary_directory();
        let records = vec![
            sample_record("first", DownloadStatus::Completed),
            sample_record("second", DownloadStatus::Failed),
        ];
        storage::save_task_records(
            &directory,
            TASKS_FILE,
            TASKS_TEMP_FILE,
            TASKS_VERSION,
            records.clone(),
        )
        .unwrap();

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
        assert_eq!(
            storage::load_task_records::<TaskRecord>(&directory, TASKS_FILE, TASKS_VERSION),
            records
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn preserves_corrupt_task_file() {
        let directory = temporary_directory();
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(TASKS_FILE), b"{not json").unwrap();

        assert!(
            storage::load_task_records::<TaskRecord>(&directory, TASKS_FILE, TASKS_VERSION)
                .is_empty()
        );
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
        storage::save_task_records(
            &directory.join(TASKS_DIRECTORY),
            TASKS_FILE,
            TASKS_TEMP_FILE,
            TASKS_VERSION,
            vec![first, second],
        )
        .unwrap();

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
        storage::save_task_records(
            &directory.join(TASKS_DIRECTORY),
            TASKS_FILE,
            TASKS_TEMP_FILE,
            TASKS_VERSION,
            vec![record],
        )
        .unwrap();

        let manager = sample_manager(directory.clone());
        let views = manager.snapshot().await;
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].status, DownloadStatus::Paused);
        assert_eq!(views[0].bytes_done, 6);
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
}

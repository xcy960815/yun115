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

mod expand;
mod oss;
mod protocol;
mod task;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock};

use crate::auth::AuthManager;
use crate::error::CoreError;
use crate::http::HttpClient;
use crate::storage::{load_task_records, prune_task_records, save_task_records};

pub use expand::{ExpandLocalPathsResult, expand_local_paths};
use expand::{ensure_relative_dir, normalize_folder_id};
use oss::{ResumeOutcome, oss_upload_file, try_resume_multipart};
pub(crate) use protocol::parse_sign_check;
pub use protocol::stage_local_file;
use protocol::{
    hash_local_file, oss_session_from_init, oss_session_from_resume, upload_get_token,
    upload_init_with_sign_check, upload_resume,
};
#[cfg(test)]
use task::UploadPart;
use task::{
    MAX_TASK_RECORDS, TASKS_DIRECTORY, TASKS_FILE, TASKS_TEMP_FILE, TASKS_VERSION, TaskRecord,
    UploadTask, ensure_running, prepare_local_file, restore_task,
};
pub use task::{UploadEnqueueOutcome, UploadItem, UploadSink, UploadStatus, UploadTaskView};

const DEFAULT_PART_SIZE: u64 = 20 * 1024 * 1024;
const MAX_UPLOAD_BATCH: usize = 100;
const MAX_CONCURRENT_UPLOADS: usize = 1;

pub(super) struct ManagerInner {
    auth: Arc<AuthManager>,
    pub(super) http: HttpClient,
    tasks: RwLock<HashMap<String, Arc<UploadTask>>>,
    pub(super) sink: UploadSink,
    wake: Notify,
    active: AsyncMutex<usize>,
    task_directory: PathBuf,
    persist_lock: AsyncMutex<()>,
    pub(super) persist_wake: Notify,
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
        for record in load_task_records::<TaskRecord>(&task_directory, TASKS_FILE, TASKS_VERSION) {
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
                    let view = {
                        let state = task.state.lock().await;
                        (!state.removed).then(|| state.to_view(&task))
                    };
                    if let Some(view) = view {
                        (inner.sink)(view);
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
            (self.inner.sink)(task.view_async().await);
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
        let view = {
            let mut state = task.state.lock().await;
            if !state.status.is_terminal() {
                state.status = UploadStatus::Cancelled;
                state.reset_speed();
                state.error = Some(CoreError::UPLOAD_CANCELLED);
                task.stop.send_replace(true);
            }
            state.to_view(&task)
        };
        (self.inner.sink)(view.clone());
        self.inner.wake.notify_one();
        self.schedule_persist();
        Ok(view)
    }

    pub async fn pause(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        let view = {
            let mut state = task.state.lock().await;
            if state.status == UploadStatus::Queued || state.status.is_running() {
                state.status = UploadStatus::Paused;
                state.reset_speed();
                state.error = None;
                task.stop.send_replace(true);
            } else if state.status != UploadStatus::Paused {
                return Err(CoreError::UPLOAD_STATE_INVALID);
            }
            state.to_view(&task)
        };
        (self.inner.sink)(view.clone());
        self.inner.persist().await?;
        Ok(view)
    }

    pub async fn resume(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        let view = {
            let mut state = task.state.lock().await;
            if state.status != UploadStatus::Paused {
                return Err(CoreError::UPLOAD_STATE_INVALID);
            }
            // 不清除 stop：旧 worker 可能尚在退出，调度器会等待它释放所有权。
            state.status = UploadStatus::Queued;
            state.error = None;
            state.to_view(&task)
        };
        (self.inner.sink)(view.clone());
        self.inner.wake.notify_one();
        self.schedule_persist();
        Ok(view)
    }

    pub async fn retry(&self, task_id: &str) -> Result<UploadTaskView, CoreError> {
        let task = self.get_task(task_id).await?;
        let view = {
            let mut state = task.state.lock().await;
            if !matches!(state.status, UploadStatus::Failed | UploadStatus::Cancelled) {
                return Err(CoreError::UPLOAD_BUSY);
            }
            state.status = UploadStatus::Queued;
            state.bytes_done = 0;
            state.reset_speed();
            state.instant = false;
            state.error = None;
            state.to_view(&task)
        };
        (self.inner.sink)(view.clone());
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
            let view = {
                let mut state = task.state.lock().await;
                if state.status == UploadStatus::Queued || state.status.is_running() {
                    state.status = UploadStatus::Paused;
                    state.reset_speed();
                    state.error = None;
                    task.stop.send_replace(true);
                    Some(state.to_view(&task))
                } else {
                    None
                }
            };
            if let Some(view) = view {
                (self.inner.sink)(view.clone());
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
            let view = {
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
                    state.reset_speed();
                    state.error = None;
                    Some(state.to_view(&task))
                } else {
                    None
                }
            };
            if let Some(view) = view {
                (self.inner.sink)(view.clone());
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
        prune_task_records(&mut records, MAX_TASK_RECORDS, |record| {
            record.status.is_terminal()
        });
        save_task_records(
            &self.task_directory,
            TASKS_FILE,
            TASKS_TEMP_FILE,
            TASKS_VERSION,
            records,
        )
    }
}

#[cfg(unix)]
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

async fn upload_one(
    inner: &ManagerInner,
    access_token: &str,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    task.set_status(&inner.sink, UploadStatus::Hashing).await;
    ensure_running(task)?;
    task.prepare_source().await?;

    let (file_sha1, pre_sha1) =
        hash_local_file(&task.local_path, task.bytes_total, Some(task)).await?;

    let init = upload_init_with_sign_check(
        &inner.http,
        access_token,
        &task.local_path,
        &task.file_name,
        task.bytes_total,
        &task.target_folder_id,
        &file_sha1,
        &pre_sha1,
    )
    .await?;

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

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use uuid::Uuid;

    use super::*;

    fn sample_upload_manager(data_directory: PathBuf) -> UploadManager {
        let http = HttpClient::new().unwrap();
        let auth = Arc::new(AuthManager::new_test(http.clone(), "123456".to_owned()));
        let task_directory = data_directory.join(TASKS_DIRECTORY);
        // 测试显式领取/释放 worker，避免后台调度访问真实账号或让队列断言竞态。
        let tasks = load_task_records::<TaskRecord>(&task_directory, TASKS_FILE, TASKS_VERSION)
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

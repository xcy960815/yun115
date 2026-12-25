use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha1::{Digest, Sha1};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::watch;
use tokio::time::timeout;

use crate::error::CoreError;
use crate::files::{get_download_source, get_download_url};
use crate::http::HttpClient;

use super::ManagerInner;
use super::limits::RateGate;
use super::task::{
    BatchDownloadItem, DownloadSink, DownloadStatus, DownloadTask, TaskControl, validate_inputs,
};

/// 单块读停滞上限；超过视为断流，失败后可从已落盘数据断点续传。
const CHUNK_STALL_LIMIT: Duration = Duration::from_secs(30);
/// 进度事件的最低间隔；事件只携带任务 ID 与数字进度。
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
const READ_BUFFER_CAPACITY: usize = 256 * 1024;
pub(super) async fn canonical_directory(directory: &str) -> Result<PathBuf, CoreError> {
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

pub(super) async fn prepare_batch_item(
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

pub(super) async fn run_download_job(inner: Arc<ManagerInner>, task: Arc<DownloadTask>) {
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

pub(super) async fn remove_temp_file(task: &DownloadTask) {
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
                    if handle_stream_control(changed, &mut control_rx, task, &mut file, sink).await {
                        drop(response);
                        drop(file);
                        return Ok(());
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
                            if handle_stream_control(changed, &mut control_rx, task, &mut file, sink).await {
                                drop(response);
                                drop(file);
                                return Ok(());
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

async fn handle_stream_control(
    changed: Result<(), watch::error::RecvError>,
    control_rx: &mut watch::Receiver<TaskControl>,
    task: &DownloadTask,
    file: &mut fs::File,
    sink: &DownloadSink,
) -> bool {
    if changed.is_err() {
        return true;
    }
    let control = *control_rx.borrow_and_update();
    match control {
        TaskControl::Pause => {
            let _ = flush_and_sync(file).await;
            true
        }
        TaskControl::Cancel => {
            remove_temp_file(task).await;
            true
        }
        TaskControl::Run => {
            if task.status() == DownloadStatus::Queued {
                task.set_downloading(sink);
            }
            false
        }
    }
}

async fn open_write(path: &Path) -> Result<fs::File, CoreError> {
    fs::OpenOptions::new()
        .write(true)
        .open(path)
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
        return Ok((open_write(temp_path).await?, Sha1::new(), 0));
    }
    if part_len > expected_size {
        let mut file = open_write(temp_path).await?;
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
    let mut file = open_write(temp_path).await?;
    file.seek(std::io::SeekFrom::Start(part_len))
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    Ok((file, hasher, part_len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_directory() -> PathBuf {
        std::env::temp_dir().join(format!("free-next-download-{}", uuid::Uuid::new_v4()))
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
}

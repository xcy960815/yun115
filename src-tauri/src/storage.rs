use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

const SETTINGS_VERSION: u32 = 1;
const SETTINGS_FILE: &str = "settings.json";
const SETTINGS_TEMP_FILE: &str = ".settings.json.tmp";
/// 用户于 2026-11-13 明确指定的固定开放平台 app_id，不接受本机配置覆盖。
pub const OPEN_API_APP_ID: &str = "100195471";
pub const DEFAULT_DOWNLOAD_CONCURRENCY: u8 = 3;
pub const MIN_DOWNLOAD_CONCURRENCY: u8 = 1;
pub const MAX_DOWNLOAD_CONCURRENCY: u8 = 5;
pub const MIN_DOWNLOAD_RATE_LIMIT_KIB: u32 = 128;
pub const MAX_DOWNLOAD_RATE_LIMIT_KIB: u32 = 1_048_576;

fn default_download_concurrency() -> u8 {
    DEFAULT_DOWNLOAD_CONCURRENCY
}

fn default_close_to_tray() -> bool {
    true
}

fn fixed_app_id() -> String {
    OPEN_API_APP_ID.to_owned()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    // 仅保留旧配置文件的序列化兼容；读取时忽略旧值，认证直接使用程序常量。
    #[serde(skip_deserializing, default = "fixed_app_id")]
    app_id: String,
    #[serde(default = "default_download_concurrency")]
    pub download_concurrency: u8,
    /// 0 表示不限速；其余为 KiB/s。
    #[serde(default)]
    pub download_rate_limit_kib: u32,
    /// 关闭主窗口时隐藏到系统托盘，而不是退出。
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            app_id: fixed_app_id(),
            download_concurrency: DEFAULT_DOWNLOAD_CONCURRENCY,
            download_rate_limit_kib: 0,
            close_to_tray: true,
        }
    }
}

pub fn validate_download_limits(concurrency: u8, rate_limit_kib: u32) -> Result<(), CoreError> {
    if !(MIN_DOWNLOAD_CONCURRENCY..=MAX_DOWNLOAD_CONCURRENCY).contains(&concurrency) {
        return Err(CoreError::INVALID_DOWNLOAD_SETTINGS);
    }
    if rate_limit_kib != 0
        && !(MIN_DOWNLOAD_RATE_LIMIT_KIB..=MAX_DOWNLOAD_RATE_LIMIT_KIB).contains(&rate_limit_kib)
    {
        return Err(CoreError::INVALID_DOWNLOAD_SETTINGS);
    }
    Ok(())
}

#[derive(Clone)]
pub struct SettingsStore {
    directory: PathBuf,
}

impl SettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn load(&self) -> Result<Settings, CoreError> {
        ensure_private_directory(&self.directory)?;
        let path = self.directory.join(SETTINGS_FILE);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Settings::default());
            }
            Err(_) => return Err(CoreError::STORAGE),
        };

        let settings: Settings = serde_json::from_slice(&bytes).map_err(|_| CoreError::STORAGE)?;
        if settings.version != SETTINGS_VERSION {
            return Err(CoreError::STORAGE);
        }
        if validate_download_limits(
            settings.download_concurrency,
            settings.download_rate_limit_kib,
        )
        .is_err()
        {
            return Err(CoreError::STORAGE);
        }
        Ok(settings)
    }

    pub fn save(&self, settings: &Settings) -> Result<(), CoreError> {
        if settings.version != SETTINGS_VERSION || settings.app_id != OPEN_API_APP_ID {
            return Err(CoreError::STORAGE);
        }
        validate_download_limits(
            settings.download_concurrency,
            settings.download_rate_limit_kib,
        )?;
        write_json_atomic(&self.directory, SETTINGS_FILE, SETTINGS_TEMP_FILE, settings)
    }
}

pub(crate) fn ensure_private_directory(directory: &Path) -> Result<(), CoreError> {
    fs::create_dir_all(directory).map_err(|_| CoreError::STORAGE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
            .map_err(|_| CoreError::STORAGE)?;
    }
    Ok(())
}

/// 同目录临时文件加重命名，避免崩溃时留下半截 JSON；目录与文件只对当前用户可读。
pub(crate) fn write_json_atomic<T: Serialize>(
    directory: &Path,
    file_name: &str,
    temporary_name: &str,
    value: &T,
) -> Result<(), CoreError> {
    ensure_private_directory(directory)?;

    let path = directory.join(file_name);
    let temporary = directory.join(temporary_name);
    match fs::remove_file(&temporary) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(CoreError::STORAGE),
    }

    let result = (|| {
        let bytes = serde_json::to_vec(value).map_err(|_| CoreError::STORAGE)?;

        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary).map_err(|_| CoreError::STORAGE)?;
        file.write_all(&bytes).map_err(|_| CoreError::STORAGE)?;
        file.sync_all().map_err(|_| CoreError::STORAGE)?;
        drop(file);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
                .map_err(|_| CoreError::STORAGE)?;
        }

        fs::rename(&temporary, &path).map_err(|_| CoreError::STORAGE)?;
        fs::File::open(directory)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| CoreError::STORAGE)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VersionedTaskFile<T> {
    pub version: u32,
    pub tasks: Vec<T>,
}

pub(crate) fn load_task_records<T: serde::de::DeserializeOwned>(
    directory: &Path,
    file_name: &str,
    expected_version: u32,
) -> Vec<T> {
    if ensure_private_directory(directory).is_err() {
        return Vec::new();
    }
    let path = directory.join(file_name);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    match serde_json::from_slice::<VersionedTaskFile<T>>(&bytes) {
        Ok(file) if file.version == expected_version => file.tasks,
        _ => {
            // 历史记录损坏时保留原文件，避免下次写入静默覆盖证据。
            let _ = fs::rename(
                &path,
                directory.join(format!("tasks.corrupt-{}.json", crate::clock::now_ms())),
            );
            Vec::new()
        }
    }
}

pub(crate) fn save_task_records<T: Serialize>(
    directory: &Path,
    file_name: &str,
    temporary_name: &str,
    version: u32,
    records: Vec<T>,
) -> Result<(), CoreError> {
    write_json_atomic(
        directory,
        file_name,
        temporary_name,
        &VersionedTaskFile {
            version,
            tasks: records,
        },
    )
    .map_err(|_| CoreError::TASK_STORAGE)
}

pub(crate) fn prune_task_records<T>(
    records: &mut Vec<T>,
    max_records: usize,
    is_terminal: impl Fn(&T) -> bool,
) {
    if records.len() <= max_records {
        return;
    }
    let mut remaining = records.len();
    records.retain(|record| {
        if remaining > max_records && is_terminal(record) {
            remaining -= 1;
            false
        } else {
            true
        }
    });
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use uuid::Uuid;

    use super::*;

    fn temporary_directory() -> PathBuf {
        std::env::temp_dir().join(format!("free-next-settings-{}", Uuid::new_v4()))
    }

    #[test]
    fn missing_file_uses_default_settings() {
        let directory = temporary_directory();
        let store = SettingsStore::new(directory.clone());
        let settings = store.load().unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.app_id, OPEN_API_APP_ID);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn saves_and_loads_with_private_permissions() {
        let directory = temporary_directory();
        let store = SettingsStore::new(directory.clone());
        let settings = Settings {
            version: SETTINGS_VERSION,
            app_id: fixed_app_id(),
            download_concurrency: 4,
            download_rate_limit_kib: 512,
            close_to_tray: true,
        };

        store.save(&settings).unwrap();
        assert_eq!(store.load().unwrap(), settings);
        assert_eq!(
            fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(directory.join(SETTINGS_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn legacy_settings_cannot_override_app_id_and_keep_local_preferences() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).unwrap();
        let store = SettingsStore::new(directory.clone());
        for legacy_id in [
            serde_json::json!("123456"),
            serde_json::json!(""),
            serde_json::Value::Null,
        ] {
            let raw = serde_json::to_vec(&serde_json::json!({
                "version": 1, "appId": legacy_id, "downloadConcurrency": 4,
                "downloadRateLimitKib": 512, "closeToTray": false
            }))
            .unwrap();
            fs::write(directory.join(SETTINGS_FILE), &raw).unwrap();
            let settings = store.load().unwrap();
            assert_eq!(settings.app_id, OPEN_API_APP_ID);
            assert_eq!(settings.download_concurrency, 4);
            assert_eq!(settings.download_rate_limit_kib, 512);
            assert!(!settings.close_to_tray);
            assert_eq!(fs::read(directory.join(SETTINGS_FILE)).unwrap(), raw);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_saving_a_different_application_identity() {
        let directory = temporary_directory();
        let store = SettingsStore::new(directory);
        let settings = Settings {
            app_id: "123456".into(),
            ..Settings::default()
        };
        assert_eq!(store.save(&settings), Err(CoreError::STORAGE));
    }

    #[test]
    fn rejects_unknown_settings_version() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(SETTINGS_FILE),
            br#"{"version":2,"appId":"123456"}"#,
        )
        .unwrap();
        let store = SettingsStore::new(directory.clone());
        assert_eq!(store.load(), Err(CoreError::STORAGE));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn fills_download_defaults_for_old_settings_files() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(SETTINGS_FILE),
            br#"{"version":1,"appId":"123456"}"#,
        )
        .unwrap();
        let store = SettingsStore::new(directory.clone());
        let settings = store.load().unwrap();
        assert_eq!(settings.download_concurrency, DEFAULT_DOWNLOAD_CONCURRENCY);
        assert_eq!(settings.download_rate_limit_kib, 0);
        assert!(settings.close_to_tray);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn preserves_close_to_tray_false() {
        let directory = temporary_directory();
        let store = SettingsStore::new(directory.clone());
        let settings = Settings {
            version: SETTINGS_VERSION,
            app_id: fixed_app_id(),
            download_concurrency: 3,
            download_rate_limit_kib: 0,
            close_to_tray: false,
        };
        store.save(&settings).unwrap();
        assert_eq!(store.load().unwrap(), settings);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn rejects_invalid_download_limits() {
        assert_eq!(
            validate_download_limits(0, 0),
            Err(CoreError::INVALID_DOWNLOAD_SETTINGS)
        );
        assert_eq!(
            validate_download_limits(6, 0),
            Err(CoreError::INVALID_DOWNLOAD_SETTINGS)
        );
        assert_eq!(
            validate_download_limits(3, MIN_DOWNLOAD_RATE_LIMIT_KIB - 1),
            Err(CoreError::INVALID_DOWNLOAD_SETTINGS)
        );
        assert_eq!(
            validate_download_limits(3, MAX_DOWNLOAD_RATE_LIMIT_KIB + 1),
            Err(CoreError::INVALID_DOWNLOAD_SETTINGS)
        );
        assert!(validate_download_limits(1, 0).is_ok());
        assert!(validate_download_limits(5, MIN_DOWNLOAD_RATE_LIMIT_KIB).is_ok());
        assert!(validate_download_limits(3, MAX_DOWNLOAD_RATE_LIMIT_KIB).is_ok());
    }

    #[test]
    fn rejects_settings_file_with_out_of_range_limits() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(SETTINGS_FILE),
            br#"{"version":1,"appId":"123456","downloadConcurrency":9,"downloadRateLimitKib":0}"#,
        )
        .unwrap();
        let store = SettingsStore::new(directory.clone());
        assert_eq!(store.load(), Err(CoreError::STORAGE));
        let _ = fs::remove_dir_all(directory);
    }
}

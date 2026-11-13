use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::Emitter;

use crate::auth::{AccountContext, AuthManager};
use crate::download::{DownloadLimits, DownloadManager};
use crate::error::CoreError;
use crate::http::HttpClient;
use crate::upload::UploadManager;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AccountProgress<'a, T> {
    account_id: &'a str,
    task: &'a T,
}

#[derive(Clone)]
pub(crate) struct AccountManagers {
    pub auth: Arc<AuthManager>,
    pub downloads: DownloadManager,
    pub uploads: UploadManager,
}

/// 每个管理器固定绑定一个账号；切换前台选择不改变在途任务的凭证和落盘目录。
pub(crate) struct AccountTransfers {
    auth: Arc<AuthManager>,
    http: HttpClient,
    limits: DownloadLimits,
    directory: PathBuf,
    app: tauri::AppHandle,
    managers: Mutex<HashMap<String, AccountManagers>>,
}

fn account_directory(root: &Path, account: &AccountContext) -> PathBuf {
    if account.legacy_data {
        root.to_owned()
    } else {
        root.join("accounts").join(&account.id)
    }
}

impl AccountTransfers {
    pub fn new(
        auth: Arc<AuthManager>,
        http: HttpClient,
        limits: DownloadLimits,
        directory: PathBuf,
        app: tauri::AppHandle,
    ) -> Self {
        Self {
            auth,
            http,
            limits,
            directory,
            app,
            managers: Mutex::new(HashMap::new()),
        }
    }

    pub fn current(&self) -> Result<AccountManagers, CoreError> {
        Ok(self.get_or_create(self.auth.account_context()?))
    }

    pub fn current_for(&self, expected_id: &str) -> Result<AccountManagers, CoreError> {
        let account = self.auth.account_context()?;
        if account.id != expected_id {
            return Err(CoreError::AUTH_CANCELLED);
        }
        Ok(self.get_or_create(account))
    }

    fn get_or_create(&self, account: AccountContext) -> AccountManagers {
        let mut managers = self.managers.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = managers.get(&account.id) {
            return existing.clone();
        }
        let auth = Arc::new(self.auth.for_account(account.clone()));
        let directory = account_directory(&self.directory, &account);
        let handle = self.app.clone();
        let account_id = account.id.clone();
        let downloads = DownloadManager::new(
            auth.clone(),
            self.http.clone(),
            Arc::new(move |task| {
                let _ = handle.emit(
                    "download:progress",
                    AccountProgress {
                        account_id: &account_id,
                        task,
                    },
                );
            }),
            directory.clone(),
            self.limits.clone(),
        );
        let handle = self.app.clone();
        let account_id = account.id.clone();
        let uploads = UploadManager::new(
            auth.clone(),
            self.http.clone(),
            Arc::new(move |task| {
                let _ = handle.emit(
                    "upload:progress",
                    AccountProgress {
                        account_id: &account_id,
                        task: &task,
                    },
                );
            }),
            directory,
        );
        let resume = downloads.clone();
        tauri::async_runtime::spawn(async move {
            resume.resume_pending().await;
        });
        let result = AccountManagers {
            auth,
            downloads,
            uploads,
        };
        managers.insert(account.id, result.clone());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_accounts_have_separate_task_directories_and_legacy_keeps_original() {
        let root = Path::new("/tmp/synthetic-yun115");
        let first = AccountContext {
            id: "first".into(),
            legacy_data: false,
        };
        let second = AccountContext {
            id: "second".into(),
            legacy_data: false,
        };
        assert_ne!(
            account_directory(root, &first),
            account_directory(root, &second)
        );
        assert_eq!(
            account_directory(
                root,
                &AccountContext {
                    legacy_data: true,
                    ..first
                }
            ),
            root
        );
    }

    #[test]
    fn progress_contains_only_owner_and_display_task() {
        let value = serde_json::to_value(AccountProgress {
            account_id: "synthetic-id",
            task: &42,
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "accountId": "synthetic-id", "task": 42 })
        );
    }
}

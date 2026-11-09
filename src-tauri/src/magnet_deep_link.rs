//! macOS/桌面 `magnet://` deep link：由 tauri-plugin-deep-link 注册 scheme，
//! 收到链接后展示主窗口并缓存，供前端云下载页取走填入添加表单。
//!
//! 真实打开系统链接需安装打包后的 .app（macOS 不能在运行时注册 scheme）。

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};

use crate::tray;

/// 待处理的 magnet 链接队列（冷启动可能先于前端 listener 到达）。
#[derive(Default)]
pub struct PendingMagnetUrls {
    urls: Mutex<Vec<String>>,
}

impl PendingMagnetUrls {
    pub fn push_many(&self, urls: Vec<String>) {
        if urls.is_empty() {
            return;
        }
        let mut guard = self
            .urls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.extend(urls);
    }

    pub fn take(&self) -> Vec<String> {
        let mut guard = self
            .urls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *guard)
    }
}

fn filter_magnet_urls(urls: &[tauri::Url]) -> Vec<String> {
    urls.iter()
        .filter(|url| url.scheme().eq_ignore_ascii_case("magnet"))
        .map(|url| url.as_str().to_string())
        .filter(|text| text.len() <= 4096 && !text.contains('\0'))
        .collect()
}

/// 写入队列、前置主窗口，并通知前端（事件可能早于 listener，故同时可 IPC take）。
pub fn ingest_magnet_urls(app: &AppHandle, urls: &[tauri::Url]) {
    let magnets = filter_magnet_urls(urls);
    if magnets.is_empty() {
        return;
    }
    if let Some(state) = app.try_state::<PendingMagnetUrls>() {
        state.push_many(magnets.clone());
    }
    tray::show_main_window(app);
    let _ = app.emit("offline:magnet", magnets);
}

pub fn take_pending(state: &PendingMagnetUrls) -> Vec<String> {
    state.take()
}

#[cfg(test)]
mod tests {
    use super::filter_magnet_urls;
    use tauri::Url;

    #[test]
    fn keeps_only_magnet_scheme() {
        let urls = vec![
            Url::parse("magnet:?xt=urn:btih:abc").unwrap(),
            Url::parse("https://example.invalid/x").unwrap(),
            Url::parse("MAGNET:?xt=urn:btih:def").unwrap(),
        ];
        let out = filter_magnet_urls(&urls);
        assert_eq!(out.len(), 2);
        assert!(out[0].starts_with("magnet:"));
        assert!(out[1].to_ascii_lowercase().starts_with("magnet:"));
    }
}

//! 官方 Open API 视频播放支持。
//!
//! 端点与字段对照 115-Desktop 1.5.6 编译产物核实（`app.cpython-311-darwin.so`，
//! 证据见 docs/archive/analysis/video.md）：`GET /open/video/play` 与
//! `GET /open/video/subtitle` 都以 `pick_code`（非空）为参数；play 响应
//! `data.video_url` 为「清晰度 → 转码地址」字典（https m3u8）；subtitle 响应
//! `data.list[]` 含 `sid`/`name`；进度保存 `POST /open/video/history`
//! 参数 `pick_code`(非空)/`time`(≥0)/`watch_end`(0|1)。
//!
//! 播放地址为一次性签名 URL，与下载地址同等敏感：只在本 crate 内流转，
//! 不注册 IPC 命令、不进入展示层；前端经 `video_proxy` 本地代理播放
//! （原应用同架构，`proxy_server_manager` + `use_localhost`）。

use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::error::CoreError;
use crate::http::{
    HttpClient, VIDEO_HISTORY_URL, VIDEO_PLAY_URL, VIDEO_SUBTITLE_URL, read_envelope,
    unwrap_envelope,
};
use crate::json;

/// 一档转码清晰度及其播放地址。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPlaySource {
    pub definition: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPlayInfo {
    pub sources: Vec<VideoPlaySource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSubtitle {
    pub sid: String,
    pub name: String,
    /// 字幕下载地址；内置条目可能缺省。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// 语言标签（服务端可能缺省）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

pub async fn get_video_play_info(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
) -> Result<VideoPlayInfo, CoreError> {
    let pick_code = validate_pick_code(pick_code)?;
    let response = http
        .get_authorized(
            VIDEO_PLAY_URL,
            &[("pick_code", pick_code.to_owned())],
            access_token,
        )
        .await?;
    parse_play_info(&response)
}

pub async fn get_video_subtitle_list(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
) -> Result<Vec<VideoSubtitle>, CoreError> {
    let pick_code = validate_pick_code(pick_code)?;
    let response = http
        .get_authorized(
            VIDEO_SUBTITLE_URL,
            &[("pick_code", pick_code.to_owned())],
            access_token,
        )
        .await?;
    parse_subtitle_list(&response)
}

/// 保存观看进度；`watch_end` 表示是否看完。
pub async fn save_video_progress(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
    position_seconds: u64,
    watch_end: bool,
) -> Result<(), CoreError> {
    let pick_code = validate_pick_code(pick_code)?;
    let watch_end = if watch_end { "1" } else { "0" };
    let response = http
        .post_form_authorized(
            VIDEO_HISTORY_URL,
            &[
                ("pick_code", pick_code),
                ("time", &position_seconds.to_string()),
                ("watch_end", watch_end),
            ],
            access_token,
        )
        .await?;
    let _ = unwrap_envelope(read_envelope(&response)?)?;
    Ok(())
}

/// 读取上次观看进度（秒）。无记录/字段缺省时为 `None`；
/// 原应用打开视频时按 `pick_code` 读取 `data.time` 续播
///（115-Desktop `_get_video_progress_seconds`，见 docs/archive/analysis/video.md）。
pub async fn get_video_progress(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
) -> Result<Option<u64>, CoreError> {
    let pick_code = validate_pick_code(pick_code)?;
    let response = http
        .get_authorized(
            VIDEO_HISTORY_URL,
            &[("pick_code", pick_code.to_owned())],
            access_token,
        )
        .await?;
    parse_video_progress(&response)
}

fn parse_video_progress(value: &Value) -> Result<Option<u64>, CoreError> {
    let envelope = read_envelope(value)?;
    if !envelope.state {
        return Ok(None);
    }
    let data = unwrap_envelope(envelope)?;
    let object = json::object(&data)?;
    let time = match object.get("time") {
        None | Some(Value::Null) => return Ok(None),
        Some(value) => json::u64(value)?,
    };
    // watch_end 为真表示已看完，不再续播。
    if let Some(watch_end) = object.get("watch_end")
        && json::flag(Some(watch_end))?
    {
        return Ok(None);
    }
    Ok(Some(time))
}

fn validate_pick_code(value: &str) -> Result<&str, CoreError> {
    let value = value.trim();
    if value.is_empty() || value.len() > 128 || value.contains('\0') {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(value)
}

fn parse_play_info(value: &Value) -> Result<VideoPlayInfo, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let video_url = object.get("video_url").ok_or(CoreError::INVALID_RESPONSE)?;
    let entries = json::object(video_url)?;
    let mut sources = Vec::with_capacity(entries.len());
    for (definition, url_value) in entries {
        if definition.is_empty() {
            return Err(CoreError::INVALID_RESPONSE);
        }
        let url = json::string(url_value)?;
        validate_https_url(url)?;
        sources.push(VideoPlaySource {
            definition: definition.clone(),
            url: url.to_owned(),
        });
    }
    if sources.is_empty() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok(VideoPlayInfo { sources })
}

fn parse_subtitle_list(value: &Value) -> Result<Vec<VideoSubtitle>, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let subtitles = match object.get("list") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(items)) => items,
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };
    let mut out = Vec::with_capacity(subtitles.len());
    for item in subtitles {
        let entry = json::object(item)?;
        let sid = match entry.get("sid") {
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            _ => return Err(CoreError::INVALID_RESPONSE),
        };
        let name = match entry.get("name") {
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            _ => return Err(CoreError::INVALID_RESPONSE),
        };
        let url = match entry.get("url") {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            _ => None,
        };
        let language = match entry.get("language") {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            _ => None,
        };
        out.push(VideoSubtitle {
            sid,
            name,
            url,
            language,
        });
    }
    Ok(out)
}

fn validate_https_url(url_text: &str) -> Result<(), CoreError> {
    let url = Url::parse(url_text).map_err(|_| CoreError::INVALID_RESPONSE)?;
    match url.scheme() == "https" && url.host_str().is_some_and(|host| !host.is_empty()) {
        true => Ok(()),
        false => Err(CoreError::INVALID_RESPONSE),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_play_info_definitions() {
        let value = json!({
            "state": 1,
            "data": {
                "video_url": {
                    "SD": "https://cdn.example.invalid/sd.m3u8?sign=1",
                    "HD": "https://cdn.example.invalid/hd.m3u8?sign=2"
                }
            }
        });
        let info = parse_play_info(&value).unwrap();
        assert_eq!(info.sources.len(), 2);
        // serde_json 按 key 排序迭代，不依赖插入顺序。
        let sd = info
            .sources
            .iter()
            .find(|source| source.definition == "SD")
            .unwrap();
        assert!(sd.url.ends_with("sign=1"));
        let hd = info
            .sources
            .iter()
            .find(|source| source.definition == "HD")
            .unwrap();
        assert!(hd.url.ends_with("sign=2"));
    }

    #[test]
    fn rejects_play_info_without_sources_or_http_url() {
        let empty = json!({ "state": 1, "data": { "video_url": {} } });
        assert_eq!(
            parse_play_info(&empty).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        let insecure = json!({
            "state": 1,
            "data": { "video_url": { "SD": "http://cdn.example.invalid/sd.m3u8" } }
        });
        assert_eq!(
            parse_play_info(&insecure).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn parses_subtitle_list_and_tolerates_missing_block() {
        let value = json!({
            "state": true,
            "data": {
                "list": [
                    { "sid": "s1", "name": "简体.srt", "url": "https://cdn.example.invalid/s1.srt" },
                    { "sid": "s2", "name": "繁体.ass" }
                ]
            }
        });
        let subtitles = parse_subtitle_list(&value).unwrap();
        assert_eq!(subtitles.len(), 2);
        assert_eq!(subtitles[0].sid, "s1");
        assert_eq!(
            subtitles[0].url.as_deref(),
            Some("https://cdn.example.invalid/s1.srt")
        );
        assert_eq!(subtitles[1].url, None);

        let none = json!({ "state": 1, "data": {} });
        assert!(parse_subtitle_list(&none).unwrap().is_empty());
    }

    #[test]
    fn parses_progress_and_skips_finished() {
        let value = json!({
            "state": true,
            "data": { "time": 300, "watch_end": 0 }
        });
        assert_eq!(parse_video_progress(&value).unwrap(), Some(300));

        let finished = json!({
            "state": true,
            "data": { "time": 1800, "watch_end": 1 }
        });
        assert_eq!(parse_video_progress(&finished).unwrap(), None);

        let no_record = json!({ "state": false });
        assert_eq!(parse_video_progress(&no_record).unwrap(), None);
        let empty = json!({ "state": true, "data": {} });
        assert_eq!(parse_video_progress(&empty).unwrap(), None);
    }

    #[tokio::test]
    async fn save_progress_validates_pick_code() {
        let http = HttpClient::new().unwrap();
        assert_eq!(
            save_video_progress(&http, "token", "  ", 10, false)
                .await
                .unwrap_err(),
            CoreError::INVALID_QUERY
        );
    }

    #[tokio::test]
    async fn play_and_subtitle_validate_pick_code() {
        let http = HttpClient::new().unwrap();
        assert_eq!(
            get_video_play_info(&http, "token", " ").await.unwrap_err(),
            CoreError::INVALID_QUERY
        );
        assert_eq!(
            get_video_subtitle_list(&http, "token", "")
                .await
                .unwrap_err(),
            CoreError::INVALID_QUERY
        );
    }
}

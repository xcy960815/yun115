//! 本地视频代理：绑定 127.0.0.1 随机端口，供前端 `<video>` 播放。
//!
//! 115 的转码播放地址与下载地址为一次性签名 URL，只在本 crate 内流转
//!（与下载引擎同一安全边界）；前端只拿到指向本代理的 127.0.0.1 地址。
//! m3u8 内容按 URI 逐行改写回代理，媒体分片与源文件按 Range 透传。
//! 架构对齐 115-Desktop 的本地代理方案（docs/archive/analysis/video.md 证据 #5）。

use std::collections::HashMap;
use std::error::Error as StdError;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use hyper::body::{Bytes, Incoming};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioExecutor, TokioIo};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use url::Url;

use crate::error::CoreError;
use crate::http::HttpClient;

/// 上游媒体请求（含分片与播放列表）的整体超时。
const MEDIA_TIMEOUT: Duration = Duration::from_secs(300);
/// m3u8 缓冲读取的最大字节数；超出视为异常响应。
const MAX_PLAYLIST_BYTES: usize = 4 * 1024 * 1024;

/// 具体错误类型：以 `Box<dyn Error>` 直接作泛型参数会触发 HRTB 限制。
#[derive(Debug)]
pub struct ProxyError(String);

impl std::fmt::Display for ProxyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl StdError for ProxyError {}

impl From<&str> for ProxyError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl From<reqwest::Error> for ProxyError {
    fn from(_: reqwest::Error) -> Self {
        Self("上游请求失败".into())
    }
}

/// reqwest 的字节流非 `Sync`，统一用仅 `Send` 的 boxed body。
type ProxyBody = std::pin::Pin<Box<dyn hyper::body::Body<Data = Bytes, Error = ProxyError> + Send>>;

/// 把 reqwest 字节流适配为 `http_body::Body`。
struct MediaBody {
    stream:
        std::pin::Pin<Box<dyn futures_core::Stream<Item = Result<Bytes, reqwest::Error>> + Send>>,
}

impl hyper::body::Body for MediaBody {
    type Data = Bytes;
    type Error = ProxyError;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match this.stream.as_mut().poll_next(cx) {
            std::task::Poll::Ready(Some(Ok(bytes))) => {
                std::task::Poll::Ready(Some(Ok(hyper::body::Frame::data(bytes))))
            }
            std::task::Poll::Ready(Some(Err(error))) => {
                std::task::Poll::Ready(Some(Err(ProxyError::from(error))))
            }
            std::task::Poll::Ready(None) => std::task::Poll::Ready(None),
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }
}

/// 打开视频播放的请求：转码（选清晰度）或源文件直连。
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum VideoOpenRequest {
    Transcode {
        file_id: String,
        /// 省略时取服务端返回的第一档。
        definition: Option<String>,
    },
    Source {
        file_id: String,
    },
}

/// 经代理下发的字幕轨：`url` 为 127.0.0.1 代理地址（SRT 已按需转 WebVTT）。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySubtitle {
    pub sid: String,
    pub name: String,
    pub url: String,
    pub language: Option<String>,
}

/// 打开结果：`url` 为本地代理地址（127.0.0.1），真实播放地址不出进程；
/// `resumeSeconds` 为云端记录的上次进度（无记录/已看完为 None）。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoOpenResult {
    pub session_id: String,
    pub url: String,
    pub definition: String,
    pub definitions: Vec<String>,
    pub resume_seconds: Option<u64>,
    pub subtitles: Vec<ProxySubtitle>,
}

/// 供 app 层匹配请求模式（serde tag 之外的伴生枚举）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoMode {
    Transcode,
    Source,
}

impl VideoOpenRequest {
    pub fn mode(&self) -> VideoMode {
        match self {
            Self::Transcode { .. } => VideoMode::Transcode,
            Self::Source { .. } => VideoMode::Source,
        }
    }

    pub fn file_id(&self) -> &str {
        match self {
            Self::Transcode { file_id, .. } | Self::Source { file_id } => file_id,
        }
    }

    pub fn definition(&self) -> Option<&str> {
        match self {
            Self::Transcode { definition, .. } => definition.as_deref(),
            Self::Source { .. } => None,
        }
    }
}

/// 一个播放会话：opaque 键 → 真实上游 URL。
/// 条目类别：媒体流按 Range 透传；字幕整体缓冲并转 WebVTT。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Media,
    Subtitle,
}

struct ProxySession {
    entries: std::sync::RwLock<HashMap<String, (String, EntryKind)>>,
    next_key: AtomicU64,
}

impl ProxySession {
    fn new() -> Self {
        Self {
            entries: std::sync::RwLock::new(HashMap::new()),
            next_key: AtomicU64::new(1),
        }
    }

    fn register(&self, url: String) -> String {
        self.register_kind(url, EntryKind::Media)
    }

    fn register_kind(&self, url: String, kind: EntryKind) -> String {
        let key = self.next_key.fetch_add(1, Ordering::SeqCst).to_string();
        self.entries
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(key.clone(), (url, kind));
        key
    }

    fn lookup(&self, key: &str) -> Option<(String, EntryKind)> {
        self.entries
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(key)
            .cloned()
    }
}

pub struct VideoProxy {
    port: u16,
    http: HttpClient,
    sessions: RwLock<HashMap<String, Arc<ProxySession>>>,
}

impl VideoProxy {
    /// 绑定 127.0.0.1 随机端口并启动服务循环。
    pub async fn start(http: HttpClient) -> Result<Arc<Self>, CoreError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let port = listener
            .local_addr()
            .map_err(|_| CoreError::LOCAL_FILE)?
            .port();
        let proxy = Arc::new(Self {
            port,
            http,
            sessions: RwLock::new(HashMap::new()),
        });

        let server = proxy.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let service = service_fn({
                    let proxy = server.clone();
                    move |request| {
                        let proxy = proxy.clone();
                        async move { proxy.handle(request).await }
                    }
                });
                tauri::async_runtime::spawn(async move {
                    let _ = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Ok(proxy)
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{port}", port = self.port)
    }

    /// 注册一个入口 URL（转码 master m3u8 或源文件下载地址），
    /// 返回 (会话 ID, 代理 URL)。URL 必须为 https。
    pub async fn open(&self, url: &str) -> Result<(String, String), CoreError> {
        validate_https(url)?;
        let session_id = uuid::Uuid::new_v4().simple().to_string();
        let session = Arc::new(ProxySession::new());
        let key = session.register(url.to_owned());
        self.sessions
            .write()
            .await
            .insert(session_id.clone(), session);
        Ok((session_id.clone(), self.proxy_url(&session_id, &key)))
    }

    /// 把字幕地址登记进已有会话，返回代理地址；会话关闭时一并清理。
    pub async fn register_subtitle(
        &self,
        session_id: &str,
        url: &str,
    ) -> Result<String, CoreError> {
        validate_https(url)?;
        let sessions = self.sessions.read().await;
        let session = sessions
            .get(session_id)
            .ok_or(CoreError::UPLOAD_TASK_UNKNOWN)?;
        let key = session.register_kind(url.to_owned(), EntryKind::Subtitle);
        Ok(self.proxy_url(session_id, &key))
    }

    pub async fn close_all(&self) {
        self.sessions.write().await.clear();
    }

    pub async fn close(&self, session_id: &str) {
        self.sessions.write().await.remove(session_id);
    }

    fn proxy_url(&self, session_id: &str, key: &str) -> String {
        format!(
            "http://127.0.0.1:{port}/{session_id}/{key}",
            port = self.port
        )
    }

    /// 解析 `/{session}/{key}`，返回 (会话, 会话 ID, 真实 URL, 条目类别)。
    async fn resolve(&self, path: &str) -> Option<(Arc<ProxySession>, String, String, EntryKind)> {
        let mut segments = path.strip_prefix('/')?.split('/');
        let session_id = segments.next()?.to_owned();
        let key = segments.next()?.to_owned();
        if key.is_empty() || segments.next().is_some() {
            return None;
        }
        let sessions = self.sessions.read().await;
        let session = sessions.get(&session_id)?.clone();
        let (url, kind) = session.lookup(&key)?;
        Some((session, session_id, url, kind))
    }

    async fn handle(&self, request: Request<Incoming>) -> Result<Response<ProxyBody>, ProxyError> {
        if request.method() != hyper::Method::GET {
            return Ok(error_response(StatusCode::METHOD_NOT_ALLOWED));
        }
        let Some((session, session_id, url, kind)) = self.resolve(request.uri().path()).await
        else {
            return Ok(error_response(StatusCode::NOT_FOUND));
        };
        let mut upstream = self.http.raw_client().get(&url).timeout(MEDIA_TIMEOUT);
        if let Some(range) = request.headers().get(hyper::header::RANGE) {
            upstream = upstream.header("Range", range);
        }
        let response = upstream.send().await.map_err(ProxyError::from)?;
        if kind == EntryKind::Subtitle {
            // 字幕整体缓冲：转 WebVTT 后以 text/vtt 下发，供 <track> 使用。
            let body = response
                .bytes()
                .await
                .map_err(|_| ProxyError("读取字幕失败".into()))?;
            if body.len() > MAX_PLAYLIST_BYTES {
                return Ok(error_response(StatusCode::BAD_GATEWAY));
            }
            let text = String::from_utf8_lossy(&body).into_owned();
            let converted = to_webvtt(&url, &text);
            return Response::builder()
                .status(StatusCode::OK)
                .header(hyper::header::CONTENT_TYPE, "text/vtt; charset=utf-8")
                .header(hyper::header::CONTENT_LENGTH, converted.len().to_string())
                .body(full_body(Bytes::from(converted)))
                .map_err(|_| ProxyError("响应构建失败".into()));
        }
        let content_type = response
            .headers()
            .get(hyper::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let looks_playlist = content_type.contains("mpegurl")
            || content_type.contains("m3u8")
            || url
                .split('?')
                .next()
                .is_some_and(|path| path.ends_with(".m3u8"));

        if looks_playlist {
            // 播放列表总是小体积，整体缓冲后改写分片地址为代理路径。
            let body = response
                .bytes()
                .await
                .map_err(|_| ProxyError("读取播放列表失败".into()))?;
            if body.len() > MAX_PLAYLIST_BYTES {
                return Ok(error_response(StatusCode::BAD_GATEWAY));
            }
            let base = Url::parse(&url).map_err(|_| ProxyError("播放列表地址无效".into()))?;
            let text = String::from_utf8_lossy(&body).into_owned();
            let rewritten = rewrite_playlist(&base, &text, &session_id, &session);
            return Response::builder()
                .status(StatusCode::OK)
                .header(hyper::header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                .header(hyper::header::CONTENT_LENGTH, rewritten.len().to_string())
                .body(full_body(Bytes::from(rewritten)))
                .map_err(|_| ProxyError("响应构建失败".into()));
        }

        let mut builder = Response::builder().status(response.status());
        for header in [
            hyper::header::CONTENT_TYPE,
            hyper::header::CONTENT_LENGTH,
            hyper::header::CONTENT_RANGE,
            hyper::header::ACCEPT_RANGES,
            hyper::header::ETAG,
            hyper::header::LAST_MODIFIED,
        ] {
            if let Some(value) = response.headers().get(&header) {
                builder = builder.header(header, value);
            }
        }
        let stream = response.bytes_stream();
        builder
            .body(media_body(Box::pin(stream)))
            .map_err(|_| ProxyError("响应构建失败".into()))
    }
}

fn media_body(
    stream: std::pin::Pin<
        Box<dyn futures_core::Stream<Item = Result<Bytes, reqwest::Error>> + Send>,
    >,
) -> ProxyBody {
    Box::pin(MediaBody { stream })
}

fn full_body(bytes: Bytes) -> ProxyBody {
    struct Once {
        bytes: Option<Bytes>,
    }
    impl hyper::body::Body for Once {
        type Data = Bytes;
        type Error = ProxyError;
        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
            std::task::Poll::Ready(self.bytes.take().map(hyper::body::Frame::data).map(Ok))
        }
    }
    let body: ProxyBody = Box::pin(Once { bytes: Some(bytes) });
    body
}

fn error_response(status: StatusCode) -> Response<ProxyBody> {
    Response::builder()
        .status(status)
        .body(full_body(Bytes::new()))
        .expect("空响应总是可构建")
}

fn validate_https(url: &str) -> Result<(), CoreError> {
    let parsed = Url::parse(url).map_err(|_| CoreError::INVALID_RESPONSE)?;
    match parsed.scheme() == "https" && parsed.host_str().is_some_and(|h| !h.is_empty()) {
        true => Ok(()),
        false => Err(CoreError::INVALID_RESPONSE),
    }
}

/// 把字幕内容转为 WebVTT：`.srt` 做时间戳逗号转点并补 `WEBVTT` 头；
/// 其余（.vtt 等）原样返回。转换失败可容忍——浏览器将忽略无法解析的轨。
fn to_webvtt(url: &str, text: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    if !path.to_ascii_lowercase().ends_with(".srt") {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str("WEBVTT\n\n");
    for line in text.lines() {
        if line.contains("-->") {
            out.push_str(&line.replace(',', "."));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// 解析播放列表 URI：绝对地址原样、相对地址按 base 解析。
fn resolve_uri(base: &Url, uri: &str) -> Option<Url> {
    if uri.contains("://") {
        Url::parse(uri).ok()
    } else {
        base.join(uri).ok()
    }
    .filter(|url| matches!(url.scheme(), "http" | "https"))
}

/// 把 m3u8 中每个 URI（行与 `URI="…"` 属性）改写为代理路径并登记映射。
fn rewrite_playlist(base: &Url, text: &str, session_id: &str, session: &ProxySession) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push_str(line);
        } else if trimmed.starts_with('#') {
            if trimmed.contains("URI=\"") {
                out.push_str(&rewrite_tag_uri(line, base, session_id, session));
            } else {
                out.push_str(line);
            }
        } else if let Some(resolved) = resolve_uri(base, trimmed) {
            let key = session.register(resolved.to_string());
            out.push_str(&format!("/{session_id}/{key}"));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// 改写标签行（如 `#EXT-X-MAP:URI="…"`）中的 URI 属性。
fn rewrite_tag_uri(line: &str, base: &Url, session_id: &str, session: &ProxySession) -> String {
    let marker = "URI=\"";
    let Some(start) = line.find(marker) else {
        return line.to_owned();
    };
    let value_start = start + marker.len();
    let Some(relative_end) = line[value_start..].find('"') else {
        return line.to_owned();
    };
    let value_end = value_start + relative_end;
    let Some(resolved) = resolve_uri(base, &line[value_start..value_end]) else {
        return line.to_owned();
    };
    let key = session.register(resolved.to_string());
    let proxy_path = format!("/{session_id}/{key}");
    format!(
        "{}{proxy_path}\"{}",
        &line[..value_start],
        &line[value_end + 1..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_relative_and_absolute_uris() {
        let session_id = "sid1234".to_owned();
        let session = ProxySession::new();
        let base = Url::parse("https://cdn.example.invalid/path/video/master.m3u8").unwrap();
        let text = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000000\nvariant.m3u8\nhttps://other.example.invalid/seg.ts\n";
        let out = rewrite_playlist(&base, text, &session_id, &session);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[2], "/sid1234/1");
        assert_eq!(lines[3], "/sid1234/2");
        assert_eq!(
            session.lookup("1").unwrap().0,
            "https://cdn.example.invalid/path/video/variant.m3u8"
        );
        assert_eq!(
            session.lookup("2").unwrap().0,
            "https://other.example.invalid/seg.ts"
        );
    }

    #[test]
    fn rewrites_map_uri_attribute() {
        let session_id = "sid1234".to_owned();
        let session = ProxySession::new();
        let base = Url::parse("https://cdn.example.invalid/v/media.m3u8").unwrap();
        let text = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\nseg1.ts\n";
        let out = rewrite_playlist(&base, text, &session_id, &session);
        assert!(out.contains("#EXT-X-MAP:URI=\"/sid1234/1\",BYTERANGE=\"720@0\""));
        assert!(out.ends_with("/sid1234/2\n"));
        assert_eq!(
            session.lookup("1").unwrap().0,
            "https://cdn.example.invalid/v/init.mp4"
        );
    }

    #[test]
    fn keeps_comments_and_blank_lines() {
        let session_id = "sid1234".to_owned();
        let session = ProxySession::new();
        let base = Url::parse("https://cdn.example.invalid/m.m3u8").unwrap();
        let text = "#EXTM3U\n#EXT-X-ENDLIST\n\n";
        let out = rewrite_playlist(&base, text, &session_id, &session);
        assert_eq!(out, "#EXTM3U\n#EXT-X-ENDLIST\n\n");
    }

    #[test]
    fn open_rejects_non_https_url() {
        assert_eq!(
            validate_https("ftp://example.invalid/a").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        assert!(validate_https("https://cdn.example.invalid/a.m3u8").is_ok());
    }

    #[test]
    fn converts_srt_to_webvtt() {
        let srt =
            "1\n00:00:01,500 --> 00:00:02,750\n你好\n\n2\n00:00:03,000 --> 00:00:04,000\n世界\n";
        let out = to_webvtt("https://cdn.example.invalid/sub.srt?sign=1", srt);
        assert!(out.starts_with("WEBVTT\n\n"));
        assert!(out.contains("00:00:01.500 --> 00:00:02.750"));
        assert!(out.contains("你好"));
        assert!(!out.contains(','));
    }

    #[test]
    fn keeps_vtt_content_unchanged() {
        let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\nhi\n";
        let out = to_webvtt("https://cdn.example.invalid/sub.vtt", vtt);
        assert_eq!(out, vtt);
    }

    #[test]
    fn resolve_uri_handles_absolute_path_reference() {
        let base = Url::parse("https://cdn.example.invalid/a/b/playlist.m3u8").unwrap();
        let resolved = resolve_uri(&base, "/absolute/seg.ts").unwrap();
        assert_eq!(
            resolved.as_str(),
            "https://cdn.example.invalid/absolute/seg.ts"
        );
    }
    #[test]
    fn video_request_accepts_frontend_camel_case_file_id() {
        for value in [
            serde_json::json!({ "mode": "source", "fileId": "123" }),
            serde_json::json!({ "mode": "transcode", "fileId": "123", "definition": "HD" }),
        ] {
            let request: VideoOpenRequest = serde_json::from_value(value).unwrap();
            assert_eq!(request.file_id(), "123");
        }
    }
}

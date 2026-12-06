use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::Value;

use crate::error::CoreError;

pub const QRCODE_STATUS_URL: &str = "https://qrcodeapi.115.com/get/status/";
pub const DEVICE_CODE_URL: &str = "https://passportapi.115.com/open/authDeviceCode";
pub const DEVICE_TOKEN_URL: &str = "https://passportapi.115.com/open/deviceCodeToToken";
pub const REFRESH_TOKEN_URL: &str = "https://passportapi.115.com/open/refreshToken";
pub const FILE_LIST_URL: &str = "https://proapi.115.com/open/ufile/files";
pub const FILE_SEARCH_URL: &str = "https://proapi.115.com/open/ufile/search";
pub const FILE_INFO_URL: &str = "https://proapi.115.com/open/folder/get_info";
pub const DOWNLOAD_URL_URL: &str = "https://proapi.115.com/open/ufile/downurl";
pub const FOLDER_ADD_URL: &str = "https://proapi.115.com/open/folder/add";
pub const FILE_UPDATE_URL: &str = "https://proapi.115.com/open/ufile/update";
pub const FILE_MOVE_URL: &str = "https://proapi.115.com/open/ufile/move";
pub const FILE_COPY_URL: &str = "https://proapi.115.com/open/ufile/copy";
pub const FILE_DELETE_URL: &str = "https://proapi.115.com/open/ufile/delete";
pub const RECYCLE_LIST_URL: &str = "https://proapi.115.com/open/rb/list";
pub const RECYCLE_REVERT_URL: &str = "https://proapi.115.com/open/rb/revert";
pub const RECYCLE_DELETE_URL: &str = "https://proapi.115.com/open/rb/del";
pub const USER_INFO_URL: &str = "https://proapi.115.com/open/user/info";
pub const OFFLINE_ADD_URLS_URL: &str = "https://proapi.115.com/open/offline/add_task_urls";
pub const OFFLINE_LIST_URL: &str = "https://proapi.115.com/open/offline/get_task_list";
pub const OFFLINE_QUOTA_URL: &str = "https://proapi.115.com/open/offline/get_quota_info";
pub const OFFLINE_DELETE_URL: &str = "https://proapi.115.com/open/offline/del_task";
pub const OFFLINE_CLEAR_URL: &str = "https://proapi.115.com/open/offline/clear_task";
pub const OFFLINE_TORRENT_URL: &str = "https://proapi.115.com/open/offline/torrent";
pub const OFFLINE_ADD_BT_URL: &str = "https://proapi.115.com/open/offline/add_task_bt";
pub const UPLOAD_INIT_URL: &str = "https://proapi.115.com/open/upload/init";
pub const UPLOAD_GET_TOKEN_URL: &str = "https://proapi.115.com/open/upload/get_token";
pub const UPLOAD_RESUME_URL: &str = "https://proapi.115.com/open/upload/resume";
pub const VIDEO_PLAY_URL: &str = "https://proapi.115.com/open/video/play";
pub const VIDEO_SUBTITLE_URL: &str = "https://proapi.115.com/open/video/subtitle";
pub const VIDEO_HISTORY_URL: &str = "https://proapi.115.com/open/video/history";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const STATUS_TIMEOUT: Duration = Duration::from_secs(65);

#[derive(Clone)]
pub struct HttpClient {
    client: Client,
    stream_client: Client,
}

fn stream_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 || attempt.url().scheme() != "https" {
            attempt.stop()
        } else {
            attempt.follow()
        }
    })
}

#[derive(Debug)]
pub struct Envelope {
    pub state: bool,
    pub code: Option<i64>,
    pub data: Value,
}

impl HttpClient {
    pub fn new() -> Result<Self, CoreError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("Yun115/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| CoreError::NETWORK)?;
        let stream_client = Client::builder()
            .redirect(stream_redirect_policy())
            .connect_timeout(Duration::from_secs(10))
            .user_agent(concat!("Yun115/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| CoreError::NETWORK)?;
        Ok(Self {
            client,
            stream_client,
        })
    }

    pub(crate) async fn post_form(
        &self,
        url: &'static str,
        fields: &[(&str, &str)],
    ) -> Result<Value, CoreError> {
        let request = self.client.post(url).form(fields);
        self.send(request).await
    }

    pub(crate) async fn get(
        &self,
        url: &'static str,
        query: &[(&str, String)],
        timeout: Duration,
    ) -> Result<Value, CoreError> {
        let request = self.client.get(url).query(query).timeout(timeout);
        self.send(request).await
    }

    pub(crate) async fn get_authorized(
        &self,
        url: &'static str,
        query: &[(&str, String)],
        token: &str,
    ) -> Result<Value, CoreError> {
        Self::with_rate_limit_retry(|| async {
            let request = self
                .client
                .get(url)
                .query(query)
                .bearer_auth(token)
                .timeout(REQUEST_TIMEOUT);
            check_read_rate_limit(self.send(request).await?)
        })
        .await
    }

    pub(crate) async fn post_form_authorized(
        &self,
        url: &'static str,
        fields: &[(&str, &str)],
        token: &str,
    ) -> Result<Value, CoreError> {
        Self::with_rate_limit_retry(|| async {
            let request = self
                .client
                .post(url)
                .form(fields)
                .bearer_auth(token)
                .timeout(REQUEST_TIMEOUT);
            self.send(request).await
        })
        .await
    }

    async fn with_rate_limit_retry<F: Future<Output = Result<Value, CoreError>>>(
        send: impl Fn() -> F,
    ) -> Result<Value, CoreError> {
        let mut retries = 0;
        let mut delay = Duration::from_secs(1);
        loop {
            match send().await {
                Err(CoreError::RATE_LIMITED) if retries < 2 => {
                    tokio::time::sleep(delay).await;
                    retries += 1;
                    delay = Duration::from_secs(3);
                }
                result => return result,
            }
        }
    }

    /// 打开下载流。文件字节的下载可能远超接口请求的 30 秒上限，
    /// 因此走独立 client：不设总超时，断流由逐块看门狗在 download 模块处理。
    pub(crate) async fn open_download_stream(
        &self,
        url: &str,
        offset: u64,
    ) -> Result<reqwest::Response, CoreError> {
        let mut request = self.stream_client.get(url);
        if offset > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        request.send().await.map_err(|_| CoreError::NETWORK)
    }

    /// 供 OSS 直传等非 115 Bearer 请求复用同一连接池。
    pub(crate) fn raw_client(&self) -> &Client {
        &self.client
    }

    pub(crate) fn stream_client(&self) -> &Client {
        &self.stream_client
    }

    async fn send(&self, request: RequestBuilder) -> Result<Value, CoreError> {
        let response = request.send().await.map_err(|_| CoreError::NETWORK)?;
        let status = response.status();

        if status == StatusCode::NOT_ACCEPTABLE || status == StatusCode::TOO_MANY_REQUESTS {
            return Err(CoreError::RATE_LIMITED);
        }

        let bytes = response.bytes().await.map_err(|_| CoreError::NETWORK)?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| {
            if status.is_success() {
                CoreError::INVALID_RESPONSE
            } else {
                CoreError::UPSTREAM_REJECTED
            }
        })?;

        if status.is_success() {
            return Ok(value);
        }

        if let Some(code) = value.get("code").and_then(Value::as_i64) {
            return Err(error_for_code(Some(code)));
        }

        match status {
            StatusCode::UNAUTHORIZED => Err(CoreError::AUTH_EXPIRED),
            _ => Err(CoreError::UPSTREAM_REJECTED),
        }
    }
}

// 列表等读取接口也会通过 HTTP 200 返回业务限流。只重试明确拒绝的读取，
// 避免把写请求或正文格式异常的响应当作可安全重放。
fn check_read_rate_limit(value: Value) -> Result<Value, CoreError> {
    if value.get("code").and_then(Value::as_i64) == Some(406) && !read_envelope(&value)?.state {
        return Err(CoreError::RATE_LIMITED);
    }
    Ok(value)
}

pub fn read_envelope(value: &Value) -> Result<Envelope, CoreError> {
    let object = crate::json::object(value)?;
    let state = match object.get("state") {
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => match number.as_u64() {
            Some(0) => false,
            Some(1) => true,
            _ => return Err(CoreError::INVALID_RESPONSE),
        },
        _ => return Err(CoreError::INVALID_RESPONSE),
    };
    let code = match object.get("code") {
        Some(Value::Number(number)) => Some(number.as_i64().ok_or(CoreError::INVALID_RESPONSE)?),
        Some(Value::Null) | None => None,
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };
    let data = object.get("data").cloned().unwrap_or(Value::Null);
    Ok(Envelope { state, code, data })
}

pub fn unwrap_envelope(envelope: Envelope) -> Result<Value, CoreError> {
    if envelope.state {
        return Ok(envelope.data);
    }
    Err(error_for_code(envelope.code))
}

pub fn error_for_code(code: Option<i64>) -> CoreError {
    match code {
        Some(40140116 | 40140119) => CoreError::AUTH_EXPIRED,
        Some(40140117 | 406) => CoreError::RATE_LIMITED,
        Some(20018) => CoreError::UPSTREAM_REJECTED,
        _ => CoreError::UPSTREAM_REJECTED,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_numeric_and_boolean_envelopes() {
        let envelope = read_envelope(&json!({"state": 1, "data": {"ok": true}})).unwrap();
        assert!(envelope.state);
        assert_eq!(unwrap_envelope(envelope).unwrap(), json!({"ok": true}));

        let envelope = read_envelope(&json!({"state": false, "code": 40140116})).unwrap();
        assert_eq!(unwrap_envelope(envelope), Err(CoreError::AUTH_EXPIRED));
    }

    #[test]
    fn maps_known_error_codes_without_using_server_text() {
        assert_eq!(error_for_code(Some(40140119)), CoreError::AUTH_EXPIRED);
        assert_eq!(error_for_code(Some(40140117)), CoreError::RATE_LIMITED);
        assert_eq!(error_for_code(Some(20018)), CoreError::UPSTREAM_REJECTED);
        assert_eq!(error_for_code(Some(999)), CoreError::UPSTREAM_REJECTED);
    }

    #[tokio::test]
    async fn retries_read_after_http_success_with_business_406() {
        let attempts = std::sync::atomic::AtomicUsize::new(0);
        let result = HttpClient::with_rate_limit_retry(|| async {
            let response = if attempts.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                json!({"state": false, "code": 406, "data": []})
            } else {
                json!({"state": true, "code": 0, "data": []})
            };
            check_read_rate_limit(response)
        })
        .await
        .unwrap();
        assert_eq!(attempts.into_inner(), 2);
        assert_eq!(result["state"], true);
        assert_eq!(
            check_read_rate_limit(json!({"code":406})),
            Err(CoreError::INVALID_RESPONSE)
        );
    }

    #[test]
    fn rejects_malformed_envelopes() {
        assert_eq!(
            read_envelope(&json!({"state": "1"})).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        assert_eq!(
            read_envelope(&json!({"state": 1, "code": "1"})).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }
}

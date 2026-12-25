use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::error::CoreError;
use crate::http::{DOWNLOAD_URL_URL, FILE_INFO_URL, HttpClient, read_envelope, unwrap_envelope};
use crate::json;

use super::listing::parse_detail_object;

/// 下载所需的云端源信息。pick_code 与 SHA-1 只在本 crate 内流转，不进入展示层。
#[derive(Debug)]
pub struct DownloadSource {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub pick_code: String,
    pub sha1: [u8; SHA1_LEN],
}

const SHA1_LEN: usize = 20;

pub async fn get_download_source(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
) -> Result<DownloadSource, CoreError> {
    if !json::is_numeric_id(file_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let response = http
        .get_authorized(
            FILE_INFO_URL,
            &[("file_id", file_id.to_owned())],
            access_token,
        )
        .await?;
    parse_download_source(&response, file_id)
}

fn parse_download_source(value: &Value, requested_id: &str) -> Result<DownloadSource, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    parse_download_source_object(json::object(&data)?, requested_id)
}

fn parse_download_source_object(
    object: &serde_json::Map<String, Value>,
    requested_id: &str,
) -> Result<DownloadSource, CoreError> {
    let detail = parse_detail_object(object, requested_id)?;
    let pick_code = json::req_str(object, "pick_code")?.to_owned();
    let sha1 = parse_sha1(json::req_str(object, "sha1")?)?;
    let size = detail.size.ok_or(CoreError::INVALID_RESPONSE)?;
    Ok(DownloadSource {
        id: detail.id,
        name: detail.name,
        size,
        pick_code,
        sha1,
    })
}

/// 用 pick_code 换取一次性的 https 下载地址；地址只在 core 内被校验与使用。
pub async fn get_download_url(
    http: &HttpClient,
    access_token: &str,
    source: &DownloadSource,
) -> Result<String, CoreError> {
    let response = http
        .post_form_authorized(
            DOWNLOAD_URL_URL,
            &[("pick_code", source.pick_code.as_str())],
            access_token,
        )
        .await?;
    parse_download_url(&response, &source.pick_code)
}

fn parse_download_url(value: &Value, pick_code: &str) -> Result<String, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    for entry in object.values() {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let Some(entry_pick_code) = entry.get("pick_code").and_then(Value::as_str) else {
            continue;
        };
        if entry_pick_code != pick_code {
            continue;
        }
        let url_object = json::object(entry.get("url").ok_or(CoreError::INVALID_RESPONSE)?)?;
        let url_text = json::req_str(url_object, "url")?;
        json::validate_https_url(url_text, CoreError::INVALID_RESPONSE)?;
        return Ok(url_text.to_owned());
    }
    Err(CoreError::INVALID_RESPONSE)
}

/// 从一次性下载 URL 的 query 解析出的限速信息；不含 URL 本身。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSpeedInfo {
    pub single_speed: u64,
    pub task_threads: u32,
    pub total_speed: u64,
    pub total_threads: u32,
}

/// 解析下载 URL query 中的 `s`/`c`/`us`/`uc`。
/// `c` 缺失时按 0；`s`/`us`/`uc` 任一缺失或非十进制非负整数则 `SPEED_INFO_MISSING`。
pub fn parse_download_speed_info(url: &str) -> Result<DownloadSpeedInfo, CoreError> {
    let parsed = Url::parse(url).map_err(|_| CoreError::SPEED_INFO_MISSING)?;
    let mut single_speed: Option<u64> = None;
    let mut task_threads: Option<u32> = None;
    let mut total_speed: Option<u64> = None;
    let mut total_threads: Option<u32> = None;
    for (key, value) in parsed.query_pairs() {
        match key.as_ref() {
            "s" if single_speed.is_none() => single_speed = Some(parse_decimal(&value)?),
            "c" if task_threads.is_none() => task_threads = Some(parse_decimal(&value)?),
            "us" if total_speed.is_none() => total_speed = Some(parse_decimal(&value)?),
            "uc" if total_threads.is_none() => total_threads = Some(parse_decimal(&value)?),
            _ => {}
        }
    }
    Ok(DownloadSpeedInfo {
        single_speed: single_speed.ok_or(CoreError::SPEED_INFO_MISSING)?,
        task_threads: task_threads.unwrap_or(0),
        total_speed: total_speed.ok_or(CoreError::SPEED_INFO_MISSING)?,
        total_threads: total_threads.ok_or(CoreError::SPEED_INFO_MISSING)?,
    })
}

fn parse_decimal<T: std::str::FromStr>(text: &str) -> Result<T, CoreError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CoreError::SPEED_INFO_MISSING);
    }
    text.parse::<T>().map_err(|_| CoreError::SPEED_INFO_MISSING)
}

fn require_pick_code(value: &Value) -> Result<(), CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    match object.get("pick_code").and_then(Value::as_str) {
        Some(text) if !text.is_empty() => Ok(()),
        _ => Err(CoreError::PICK_CODE_MISSING),
    }
}

/// 取下载地址并解析限速；URL / pick_code 不离开本函数。
pub async fn analyze_download_speed(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
) -> Result<DownloadSpeedInfo, CoreError> {
    if !json::is_numeric_id(file_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let info_response = http
        .get_authorized(
            FILE_INFO_URL,
            &[("file_id", file_id.to_owned())],
            access_token,
        )
        .await?;
    require_pick_code(&info_response)?;
    let source = parse_download_source(&info_response, file_id)?;
    let url = match get_download_url(http, access_token, &source).await {
        Ok(url) => url,
        Err(error)
            if error == CoreError::AUTH_EXPIRED
                || error == CoreError::NETWORK
                || error == CoreError::RATE_LIMITED
                || error == CoreError::AUTH_REQUIRED =>
        {
            return Err(error);
        }
        Err(_) => return Err(CoreError::DOWNLOAD_URL_FAILED),
    };
    let info = parse_download_speed_info(&url)?;
    drop(url);
    Ok(info)
}

fn parse_sha1(value: &str) -> Result<[u8; SHA1_LEN], CoreError> {
    if value.len() != SHA1_LEN * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let mut digest = [0u8; SHA1_LEN];
    for (index, digest_byte) in digest.iter_mut().enumerate() {
        let hex = &value[index * 2..index * 2 + 2];
        *digest_byte = u8::from_str_radix(hex, 16).map_err(|_| CoreError::INVALID_RESPONSE)?;
    }
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn download_source_response() -> Value {
        json!({
            "state": true,
            "data": {
                "file_id": "98765432109876543210",
                "file_name": "记录.txt",
                "file_size": 1024,
                "pick_code": "private-pick-code",
                "sha1": "0123456789ABCDEF0123456789abcdef01234567"
            }
        })
    }

    #[test]
    fn parses_download_source_with_binary_sha1() {
        let source =
            parse_download_source(&download_source_response(), "98765432109876543210").unwrap();
        assert_eq!(source.name, "记录.txt");
        assert_eq!(source.size, 1024);
        assert_eq!(source.pick_code, "private-pick-code");
        assert_eq!(
            source.sha1,
            [
                0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
                0xcd, 0xef, 0x01, 0x23, 0x45, 0x67
            ]
        );
    }

    #[test]
    fn rejects_download_source_without_sha1_or_size() {
        let mut response = download_source_response();
        response["data"]["sha1"] = json!("short");
        assert_eq!(
            parse_download_source(&response, "98765432109876543210").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );

        let mut response = download_source_response();
        response["data"]
            .as_object_mut()
            .unwrap()
            .remove("file_size");
        assert_eq!(
            parse_download_source(&response, "98765432109876543210").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn parses_download_url_matching_pick_code() {
        let response = json!({
            "state": true,
            "data": {
                "111": {"pick_code": "other-pick-code"},
                "222": {
                    "pick_code": "private-pick-code",
                    "url": {"url": "https://cdn.invalid/file?sign=secret"}
                }
            }
        });
        let url = parse_download_url(&response, "private-pick-code").unwrap();
        assert_eq!(url, "https://cdn.invalid/file?sign=secret");
    }

    #[test]
    fn rejects_download_url_without_https_or_match() {
        let response = json!({
            "state": true,
            "data": {
                "222": {
                    "pick_code": "private-pick-code",
                    "url": {"url": "http://cdn.invalid/file"}
                }
            }
        });
        assert_eq!(
            parse_download_url(&response, "private-pick-code").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );

        let response = json!({
            "state": true,
            "data": {"222": {"pick_code": "other-pick-code", "url": {"url": "https://cdn.invalid/file"}}}
        });
        assert_eq!(
            parse_download_url(&response, "private-pick-code").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn parses_download_speed_info_from_query() {
        let info = parse_download_speed_info(
            "https://cdn.invalid/file?t=1&s=524288000&k=x&us=5242880000&uc=10&c=0&sign=secret",
        )
        .unwrap();
        assert_eq!(info.single_speed, 524_288_000);
        assert_eq!(info.task_threads, 0);
        assert_eq!(info.total_speed, 5_242_880_000);
        assert_eq!(info.total_threads, 10);
        let serialized = serde_json::to_value(&info).unwrap();
        assert_eq!(serialized["singleSpeed"], 524_288_000u64);
        assert_eq!(serialized["taskThreads"], 0);
        assert_eq!(serialized["totalSpeed"], 5_242_880_000u64);
        assert_eq!(serialized["totalThreads"], 10);
        assert!(!serialized.to_string().contains("cdn.invalid"));
        assert!(!serialized.to_string().contains("sign=secret"));
    }

    #[test]
    fn download_speed_info_defaults_missing_c_to_zero() {
        let info =
            parse_download_speed_info("https://cdn.invalid/file?s=1024&us=2048&uc=3").unwrap();
        assert_eq!(info.task_threads, 0);
        assert_eq!(info.single_speed, 1024);
        assert_eq!(info.total_speed, 2048);
        assert_eq!(info.total_threads, 3);
    }

    #[test]
    fn rejects_download_speed_info_missing_required_keys() {
        for url in [
            "https://cdn.invalid/file?c=1&us=1&uc=1",
            "https://cdn.invalid/file?s=1&c=1&uc=1",
            "https://cdn.invalid/file?s=1&c=1&us=1",
            "https://cdn.invalid/file?s=1&us=1&uc=abc",
            "https://cdn.invalid/file?s=-1&us=1&uc=1",
            "not-a-url",
            "https://cdn.invalid/file",
        ] {
            assert_eq!(
                parse_download_speed_info(url).unwrap_err(),
                CoreError::SPEED_INFO_MISSING,
                "url={url}"
            );
        }
    }

    #[test]
    fn rejects_info_without_pick_code_for_speed_analysis() {
        let mut response = download_source_response();
        response["data"]
            .as_object_mut()
            .unwrap()
            .remove("pick_code");
        assert_eq!(
            require_pick_code(&response).unwrap_err(),
            CoreError::PICK_CODE_MISSING
        );
        response = download_source_response();
        response["data"]["pick_code"] = json!("");
        assert_eq!(
            require_pick_code(&response).unwrap_err(),
            CoreError::PICK_CODE_MISSING
        );
        // 下载源解析仍走通用 INVALID_RESPONSE，避免污染下载错误文案。
        assert_eq!(
            parse_download_source(&response, "98765432109876543210").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }
}

use std::io::SeekFrom;
use std::path::Path;

use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::error::CoreError;
use crate::http::{
    HttpClient, UPLOAD_GET_TOKEN_URL, UPLOAD_INIT_URL, UPLOAD_RESUME_URL, read_envelope,
    unwrap_envelope,
};
use crate::json::{self, hex_upper};

use super::expand::normalize_folder_id;
use super::oss::oss_put_object_inner;
use super::task::{UploadTask, ensure_running};

const PRE_HASH_BYTES: u64 = 128 * 1024;

fn target_param(folder_id: &str) -> String {
    format!("U_1_{folder_id}")
}

pub(super) async fn hash_local_file(
    path: &Path,
    total: u64,
    task: Option<&UploadTask>,
) -> Result<(String, String), CoreError> {
    let mut file = File::open(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut full = Sha1::new();
    let mut pre = Sha1::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut read_total = 0u64;

    loop {
        if let Some(task) = task {
            ensure_running(task)?;
        }
        let n = file
            .read(&mut buf)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        if n == 0 {
            break;
        }
        full.update(&buf[..n]);
        let pre_remain = PRE_HASH_BYTES.saturating_sub(read_total);
        if pre_remain > 0 {
            let take = (n as u64).min(pre_remain) as usize;
            pre.update(&buf[..take]);
        }
        read_total += n as u64;
    }
    if read_total != total {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    Ok((
        hex_upper(full.finalize().as_slice()),
        hex_upper(pre.finalize().as_slice()),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn upload_init_with_sign_check(
    http: &HttpClient,
    access_token: &str,
    local_path: &Path,
    file_name: &str,
    file_size: u64,
    target_folder_id: &str,
    file_sha1: &str,
    pre_sha1: &str,
) -> Result<UploadInitResult, CoreError> {
    let mut init = upload_init(
        http,
        access_token,
        &UploadInitParams {
            file_name,
            file_size,
            target_folder_id,
            file_sha1,
            pre_sha1,
            sign_key: None,
            sign_val: None,
        },
    )
    .await?;
    if matches!(init.status, 6..=8) {
        let sign_check = init.sign_check.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_key = init.sign_key.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let sign_val = hash_sign_range(local_path, &sign_check).await?;
        init = upload_init(
            http,
            access_token,
            &UploadInitParams {
                file_name,
                file_size,
                target_folder_id,
                file_sha1,
                pre_sha1,
                sign_key: Some(&sign_key),
                sign_val: Some(&sign_val),
            },
        )
        .await?;
    }
    Ok(init)
}

async fn hash_sign_range(path: &Path, sign_check: &str) -> Result<String, CoreError> {
    let (start, end) = parse_sign_check(sign_check)?;
    if end < start {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let len = end - start + 1;
    if len > 16 * 1024 * 1024 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let mut file = File::open(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    file.seek(SeekFrom::Start(start))
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    let mut hasher = Sha1::new();
    let mut remaining = len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = file
            .read(&mut buf[..want])
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        if n == 0 {
            return Err(CoreError::LOCAL_FILE);
        }
        hasher.update(&buf[..n]);
        remaining -= n as u64;
    }
    Ok(hex_upper(hasher.finalize().as_slice()))
}

/// 解析服务端二次认证的 `sign_check` 区间（"start-end"）。
/// rename 等写操作复用同一格式（见 docs/archive/analysis/write-ops.md）。
pub(crate) fn parse_sign_check(value: &str) -> Result<(u64, u64), CoreError> {
    let mut parts = value.split('-');
    let start = parts
        .next()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .parse::<u64>()
        .map_err(|_| CoreError::INVALID_RESPONSE)?;
    let end = parts
        .next()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .parse::<u64>()
        .map_err(|_| CoreError::INVALID_RESPONSE)?;
    if parts.next().is_some() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok((start, end))
}

/// 将本地文件上传（或秒传）到目标目录，返回 BT 离线所需的 pick_code + SHA-1。
/// 仅用于小文件（如 `.torrent`）；不进入上传任务队列，不向展示层回传凭证。
#[derive(Debug, Clone)]
pub struct StagedCloudFile {
    pub pick_code: String,
    pub sha1_hex: String,
}

const MAX_STAGE_BYTES: u64 = 32 * 1024 * 1024;

pub async fn stage_local_file(
    http: &HttpClient,
    access_token: &str,
    local_path: &Path,
    target_folder_id: &str,
) -> Result<StagedCloudFile, CoreError> {
    let folder_id = normalize_folder_id(target_folder_id)?;
    let meta = std::fs::metadata(local_path).map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    if !meta.is_file() {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let file_size = meta.len();
    if file_size == 0 || file_size > MAX_STAGE_BYTES {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let file_name = local_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or(CoreError::INVALID_NAME)?;
    if file_name.len() > 255 {
        return Err(CoreError::INVALID_NAME);
    }

    let (file_sha1, pre_sha1) = hash_local_file(local_path, file_size, None).await?;
    let init = upload_init_with_sign_check(
        http,
        access_token,
        local_path,
        file_name,
        file_size,
        &folder_id,
        &file_sha1,
        &pre_sha1,
    )
    .await?;

    if init.status == 2 {
        let file_id = init.file_id.clone().ok_or(CoreError::INVALID_RESPONSE)?;
        let source = crate::files::get_download_source(http, access_token, &file_id).await?;
        return Ok(StagedCloudFile {
            pick_code: source.pick_code,
            sha1_hex: hex_upper(&source.sha1),
        });
    }

    let pick_code = init
        .pick_code
        .clone()
        .filter(|value| !value.is_empty())
        .ok_or(CoreError::INVALID_RESPONSE)?;
    let session = oss_session_from_init(&init)?;
    let token = upload_get_token(http, access_token).await?;
    let callback_pick_code =
        oss_put_object_inner(http, &token, &session, local_path, file_size, None).await?;
    Ok(StagedCloudFile {
        // 回调数据中的 pick_code 是 115 落库后的权威值；缺失时回退 init 返回值。
        pick_code: callback_pick_code.unwrap_or(pick_code),
        sha1_hex: file_sha1,
    })
}

struct UploadInitParams<'a> {
    file_name: &'a str,
    file_size: u64,
    target_folder_id: &'a str,
    file_sha1: &'a str,
    pre_sha1: &'a str,
    sign_key: Option<&'a str>,
    sign_val: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub(super) struct UploadInitResult {
    pub(super) status: i64,
    pub(super) pick_code: Option<String>,
    file_id: Option<String>,
    sign_key: Option<String>,
    sign_check: Option<String>,
    bucket: Option<String>,
    object: Option<String>,
    callback: Option<String>,
    callback_var: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct UploadResumeResult {
    bucket: Option<String>,
    object: Option<String>,
    callback: Option<String>,
    callback_var: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct OssToken {
    pub(super) endpoint: String,
    pub(super) access_key_id: String,
    pub(super) access_key_secret: String,
    pub(super) security_token: String,
}

#[derive(Debug, Clone)]
pub(super) struct OssSession {
    pub(super) bucket: String,
    pub(super) object: String,
    pub(super) callback: String,
    pub(super) callback_var: String,
}

async fn upload_init(
    http: &HttpClient,
    access_token: &str,
    params: &UploadInitParams<'_>,
) -> Result<UploadInitResult, CoreError> {
    let size = params.file_size.to_string();
    let target = target_param(params.target_folder_id);
    let mut fields: Vec<(&str, &str)> = vec![
        ("file_name", params.file_name),
        ("file_size", size.as_str()),
        ("target", target.as_str()),
        ("fileid", params.file_sha1),
        ("preid", params.pre_sha1),
    ];
    if let (Some(sign_key), Some(sign_val)) = (params.sign_key, params.sign_val) {
        fields.push(("sign_key", sign_key));
        fields.push(("sign_val", sign_val));
    }
    let response = http
        .post_form_authorized(UPLOAD_INIT_URL, &fields, access_token)
        .await?;
    parse_upload_init(&response)
}

pub(super) async fn upload_get_token(
    http: &HttpClient,
    access_token: &str,
) -> Result<OssToken, CoreError> {
    let response = http
        .get_authorized(UPLOAD_GET_TOKEN_URL, &[], access_token)
        .await?;
    parse_upload_token(&response)
}

pub(super) async fn upload_resume(
    http: &HttpClient,
    access_token: &str,
    file_size: u64,
    target_folder_id: &str,
    file_sha1: &str,
    pick_code: &str,
) -> Result<UploadResumeResult, CoreError> {
    let size = file_size.to_string();
    let target = target_param(target_folder_id);
    let response = http
        .post_form_authorized(
            UPLOAD_RESUME_URL,
            &[
                ("file_size", size.as_str()),
                ("target", target.as_str()),
                ("fileid", file_sha1),
                ("pick_code", pick_code),
            ],
            access_token,
        )
        .await?;
    parse_upload_resume(&response)
}

fn parse_upload_init(value: &Value) -> Result<UploadInitResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let status = json::i64(object.get("status").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let pick_code = optional_nonempty(object.get("pick_code"))?;
    let sign_key = optional_nonempty(object.get("sign_key"))?;
    let sign_check = optional_nonempty(object.get("sign_check"))?;
    let bucket = optional_nonempty(object.get("bucket"))?;
    let object_key = optional_nonempty(object.get("object"))?;
    let (callback, callback_var) = parse_callback(object.get("callback"))?;
    let file_id = optional_nonempty(object.get("file_id"))?;
    Ok(UploadInitResult {
        status,
        pick_code,
        file_id,
        sign_key,
        sign_check,
        bucket,
        object: object_key,
        callback,
        callback_var,
    })
}

fn parse_upload_resume(value: &Value) -> Result<UploadResumeResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    // pick_code is returned by resume but resume flow already holds the active code.
    let _pick_code = optional_nonempty(object.get("pick_code"))?;
    let bucket = optional_nonempty(object.get("bucket"))?;
    let object_key = optional_nonempty(object.get("object"))?;
    let (callback, callback_var) = parse_callback(object.get("callback"))?;
    Ok(UploadResumeResult {
        bucket,
        object: object_key,
        callback,
        callback_var,
    })
}

fn parse_upload_token(value: &Value) -> Result<OssToken, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let endpoint =
        json::string(object.get("endpoint").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let access_key_id = json::string(
        object
            .get("AccessKeyId")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    let access_key_secret = json::string(
        object
            .get("AccessKeySecret")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    let security_token = json::string(
        object
            .get("SecurityToken")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?
    .to_owned();
    Ok(OssToken {
        endpoint,
        access_key_id,
        access_key_secret,
        security_token,
    })
}

fn optional_nonempty(value: Option<&Value>) -> Result<Option<String>, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn parse_callback(value: Option<&Value>) -> Result<(Option<String>, Option<String>), CoreError> {
    match value {
        None | Some(Value::Null) => Ok((None, None)),
        Some(Value::Array(items)) => {
            let first = items.first().ok_or(CoreError::INVALID_RESPONSE)?;
            parse_callback_object(first)
        }
        Some(Value::Object(_)) => parse_callback_object(value.unwrap()),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn parse_callback_object(value: &Value) -> Result<(Option<String>, Option<String>), CoreError> {
    let object = json::object(value)?;
    let callback = optional_nonempty(object.get("callback"))?;
    let callback_var = optional_nonempty(object.get("callback_var"))?;
    Ok((callback, callback_var))
}

fn oss_session_parts(
    bucket: &Option<String>,
    object: &Option<String>,
    callback: &Option<String>,
    callback_var: &Option<String>,
) -> Result<OssSession, CoreError> {
    Ok(OssSession {
        bucket: bucket.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        object: object.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback: callback.clone().ok_or(CoreError::INVALID_RESPONSE)?,
        callback_var: callback_var.clone().ok_or(CoreError::INVALID_RESPONSE)?,
    })
}

pub(super) fn oss_session_from_init(init: &UploadInitResult) -> Result<OssSession, CoreError> {
    oss_session_parts(
        &init.bucket,
        &init.object,
        &init.callback,
        &init.callback_var,
    )
}

pub(super) fn oss_session_from_resume(
    resume: &UploadResumeResult,
) -> Result<OssSession, CoreError> {
    oss_session_parts(
        &resume.bucket,
        &resume.object,
        &resume.callback,
        &resume.callback_var,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_init_instant_and_upload() {
        let instant = json!({
            "state": 1,
            "data": {
                "status": 2,
                "pick_code": "",
                "file_id": "123",
                "target": "U_1_0"
            }
        });
        let parsed = parse_upload_init(&instant).unwrap();
        assert_eq!(parsed.status, 2);

        let need_upload = json!({
            "state": true,
            "data": {
                "status": 1,
                "pick_code": "abc",
                "bucket": "bucket",
                "object": "obj/key",
                "callback": {
                    "callback": "{\"foo\":1}",
                    "callback_var": "{\"bar\":2}"
                }
            }
        });
        let parsed = parse_upload_init(&need_upload).unwrap();
        assert_eq!(parsed.status, 1);
        assert_eq!(parsed.pick_code.as_deref(), Some("abc"));
        assert_eq!(parsed.bucket.as_deref(), Some("bucket"));
        assert_eq!(parsed.callback.as_deref(), Some("{\"foo\":1}"));
    }

    #[test]
    fn parses_sign_check_and_token() {
        assert_eq!(parse_sign_check("10-20").unwrap(), (10, 20));
        let token = json!({
            "state": 1,
            "data": {
                "endpoint": "https://oss-cn-shenzhen.aliyuncs.com",
                "AccessKeyId": "id",
                "AccessKeySecret": "secret",
                "SecurityToken": "sts",
                "expiration": "2026-01-01T00:00:00Z"
            }
        });
        let parsed = parse_upload_token(&token).unwrap();
        assert_eq!(parsed.access_key_id, "id");
    }

    #[test]
    fn target_param_prefixes_folder_id() {
        assert_eq!(target_param("0"), "U_1_0");
    }
}

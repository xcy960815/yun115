use std::io::SeekFrom;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha1::Sha1;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::error::CoreError;
use crate::http::HttpClient;
use crate::json;

use super::protocol::{OssSession, OssToken};
use super::task::{UploadPart, UploadSink, UploadStatus, UploadTask, ensure_running};
use super::{DEFAULT_PART_SIZE, ManagerInner};

type HmacSha1 = Hmac<Sha1>;

const OSS_REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// 校验携带回调头的 OSS 请求结果：OSS 在回调失败时返回 203（非 200），
/// 成功时响应体为 115 回调结果 `{"state":…,"data":{"pick_code":…}}`。
/// 原应用同样解析该响应并在回调失败时报错（docs/archive/analysis/upload.md 证据 #8）。
/// 返回回调数据中的 pick_code（可能缺省）。
async fn verify_callback_response(
    response: reqwest::Response,
) -> Result<Option<String>, CoreError> {
    if response.status().as_u16() != 200 {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let body = response.text().await.map_err(|_| CoreError::NETWORK)?;
    parse_callback_body(&body)
}

fn parse_callback_body(body: &str) -> Result<Option<String>, CoreError> {
    let value: Value =
        serde_json::from_str(body.trim()).map_err(|_| CoreError::INVALID_RESPONSE)?;
    let object = json::object(&value)?;
    let state_ok = match object.get("state") {
        Some(Value::Bool(passed)) => *passed,
        Some(Value::Number(number)) => number.as_i64().unwrap_or(1) != 0,
        _ => false,
    };
    if !state_ok {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let data = object.get("data").ok_or(CoreError::INVALID_RESPONSE)?;
    let data = json::object(data)?;
    match data.get("pick_code") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

#[allow(clippy::too_many_arguments)]
async fn oss_send(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    method: reqwest::Method,
    url: &str,
    resource: &str,
    content_type: &str,
    with_callback: bool,
    body: Option<Vec<u8>>,
) -> Result<reqwest::Response, CoreError> {
    let date = gmt_now();
    let callbacks = with_callback.then(|| (b64(&session.callback), b64(&session.callback_var)));
    let canonical_headers = match &callbacks {
        Some((cb, cb_var)) => format!(
            "x-oss-callback:{cb}\nx-oss-callback-var:{cb_var}\nx-oss-security-token:{}\n",
            token.security_token
        ),
        None => format!("x-oss-security-token:{}\n", token.security_token),
    };
    let signature = oss_sign(
        &token.access_key_secret,
        method.as_str(),
        "",
        content_type,
        &date,
        &canonical_headers,
        resource,
    )?;
    let mut req = http
        .raw_client()
        .request(method, url)
        .header("Date", &date)
        .header(
            "Authorization",
            format!("OSS {}:{}", token.access_key_id, signature),
        )
        .header("x-oss-security-token", &token.security_token)
        .timeout(OSS_REQUEST_TIMEOUT);
    if !content_type.is_empty() {
        req = req.header("Content-Type", content_type);
    }
    if let Some((cb, cb_var)) = &callbacks {
        req = req
            .header("x-oss-callback", cb)
            .header("x-oss-callback-var", cb_var);
    }
    if let Some(body) = body {
        req = req.body(body);
    }
    req.send().await.map_err(|_| CoreError::NETWORK)
}

pub(super) async fn oss_put_object_inner(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    local_path: &Path,
    file_size: u64,
    progress: Option<(&UploadTask, &UploadSink)>,
) -> Result<Option<String>, CoreError> {
    if let Some((task, _)) = progress {
        ensure_running(task)?;
    }
    let host = oss_host(token, &session.bucket)?;
    let url = format!("https://{host}/{}", session.object);
    let resource = format!("/{}/{}", session.bucket, session.object);

    let mut file = File::open(local_path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let mut body = Vec::with_capacity(file_size as usize);
    file.read_to_end(&mut body)
        .await
        .map_err(|_| CoreError::LOCAL_FILE)?;
    if let Some((task, _)) = progress {
        ensure_running(task)?;
    } else if body.len() as u64 != file_size {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }

    let response = oss_send(
        http,
        token,
        session,
        reqwest::Method::PUT,
        &url,
        &resource,
        "application/octet-stream",
        true,
        Some(body),
    )
    .await?;

    let pick_code = verify_callback_response(response).await?;
    if let Some((task, sink)) = progress {
        task.set_progress(sink, task.bytes_total, UploadStatus::Uploading)
            .await;
    }
    Ok(pick_code)
}

fn cal_part_size(file_size: u64) -> u64 {
    let mut part_size = DEFAULT_PART_SIZE;
    if file_size > part_size {
        // 对齐 OpenList 115_open/upload.go 的分片阶梯（避免超过 10000 片）。
        const TB: u64 = 1024 * 1024 * 1024 * 1024;
        const GB: u64 = 1024 * 1024 * 1024;
        if file_size > TB {
            part_size = 5 * GB;
        } else if file_size > 768 * GB {
            part_size = 109_951_163;
        } else if file_size > 512 * GB {
            part_size = 82_463_373;
        } else if file_size > 384 * GB {
            part_size = 54_975_582;
        } else if file_size > 256 * GB {
            part_size = 41_231_687;
        } else if file_size > 128 * GB {
            part_size = 27_487_791;
        }
    }
    part_size
}

pub(super) async fn oss_upload_file(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    if task.bytes_total <= DEFAULT_PART_SIZE {
        oss_put_object_inner(
            &inner.http,
            token,
            session,
            &task.local_path,
            task.bytes_total,
            Some((task, &inner.sink)),
        )
        .await?;
        Ok(())
    } else {
        oss_multipart_upload(inner, token, session, task).await
    }
}

/// 合并本地与远端已传分片：按分片号去重，远端为准（服务端是权威状态），
/// 结果按分片号升序。
fn merge_parts(local: &[UploadPart], remote: &[UploadPart]) -> Vec<UploadPart> {
    let mut merged: Vec<UploadPart> = remote.to_vec();
    for part in local {
        if !merged.iter().any(|existing| existing.number == part.number) {
            merged.push(part.clone());
        }
    }
    merged.sort_by_key(|part| part.number);
    merged
}

/// 已传分片对应的字节数：第 n 片大小 = min(part_size, total - (n-1)*part_size)。
pub(super) fn uploaded_bytes_from_parts(numbers: &[i32], part_size: u64, total: u64) -> u64 {
    numbers
        .iter()
        .filter(|number| **number >= 1)
        .map(|number| {
            let offset =
                (u64::try_from(*number).unwrap_or(0).saturating_sub(1)).saturating_mul(part_size);
            total.saturating_sub(offset).min(part_size)
        })
        .fold(0u64, u64::saturating_add)
        .min(total)
}

/// 从 OSS ListParts XML 提取分片列表；ETag 去掉包裹引号以与响应头形态一致。
fn parse_list_parts_xml(xml: &str) -> Vec<UploadPart> {
    let mut parts = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<Part>") {
        let Some(end) = rest[start..].find("</Part>") else {
            break;
        };
        let block = &rest[start..start + end];
        let number =
            extract_xml_tag(block, "PartNumber").and_then(|text| text.trim().parse::<i32>().ok());
        let etag =
            extract_xml_tag(block, "ETag").map(|text| text.trim().trim_matches('"').to_owned());
        if let (Some(number), Some(etag)) = (number, etag)
            && !etag.is_empty()
        {
            parts.push(UploadPart { number, etag });
        }
        rest = &rest[start + end + "</Part>".len()..];
    }
    parts
}

/// ListParts 分页是否未完（`<IsTruncated>true</IsTruncated>`）。
fn list_parts_truncated(xml: &str) -> Option<i64> {
    let truncated = extract_xml_tag(xml, "IsTruncated")?;
    truncated.trim().eq_ignore_ascii_case("true").then(|| {
        extract_xml_tag(xml, "NextPartNumberMarker")
            .and_then(|text| text.trim().parse::<i64>().ok())
            .unwrap_or_default()
    })
}

/// 恢复分片的两种结果：完成，或 OSS 会话已失效（回退全新上传）。
pub(super) enum ResumeOutcome {
    Completed,
    SessionGone,
}

fn oss_host(token: &OssToken, bucket: &str) -> Result<String, CoreError> {
    let endpoint = token.endpoint.trim();
    let without_scheme = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"))
        .unwrap_or(endpoint)
        .trim_end_matches('/');
    if without_scheme.is_empty() || bucket.is_empty() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    Ok(format!("{bucket}.{without_scheme}"))
}

fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
}

fn oss_sign(
    secret: &str,
    method: &str,
    content_md5: &str,
    content_type: &str,
    date: &str,
    canonical_headers: &str,
    canonical_resource: &str,
) -> Result<String, CoreError> {
    let string_to_sign = format!(
        "{method}\n{content_md5}\n{content_type}\n{date}\n{canonical_headers}{canonical_resource}"
    );
    let mut mac =
        HmacSha1::new_from_slice(secret.as_bytes()).map_err(|_| CoreError::INVALID_RESPONSE)?;
    mac.update(string_to_sign.as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}

fn gmt_now() -> String {
    httpdate::fmt_http_date(std::time::SystemTime::now())
}

/// OSS 分片上传上下文（避免 `upload_selected_parts` 参数过多触发 clippy）。
struct SelectedPartsCtx<'a> {
    inner: &'a ManagerInner,
    token: &'a OssToken,
    session: &'a OssSession,
    task: &'a Arc<UploadTask>,
    host: &'a str,
    upload_id: &'a str,
    part_size: u64,
}

/// 按分片号逐片上传（seek 到分片偏移），每片完成后更新任务续传态并调度落盘。
async fn upload_selected_parts(
    ctx: &SelectedPartsCtx<'_>,
    numbers: &[i32],
    file: &mut File,
) -> Result<Vec<UploadPart>, CoreError> {
    let mut uploaded = Vec::with_capacity(numbers.len());
    for &number in numbers {
        ensure_running(ctx.task)?;
        let offset = (u64::try_from(number).unwrap_or(1).saturating_sub(1)) * ctx.part_size;
        let this_size = (ctx.task.bytes_total - offset).min(ctx.part_size);
        file.seek(SeekFrom::Start(offset))
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let mut buf = vec![0u8; this_size as usize];
        file.read_exact(&mut buf)
            .await
            .map_err(|_| CoreError::LOCAL_FILE)?;
        let etag = oss_upload_part(
            &ctx.inner.http,
            ctx.token,
            ctx.session,
            ctx.host,
            ctx.upload_id,
            number,
            &buf,
        )
        .await?;
        let part = UploadPart {
            number,
            etag: etag.clone(),
        };
        uploaded.push(part.clone());
        {
            let mut state = ctx.task.state.lock().await;
            state.upload_id = Some(ctx.upload_id.to_owned());
            state.part_size = Some(ctx.part_size);
            if !state
                .uploaded_parts
                .iter()
                .any(|existing| existing.number == number)
            {
                state.uploaded_parts.push(part);
            }
            let done = uploaded_bytes_from_parts(
                &state
                    .uploaded_parts
                    .iter()
                    .map(|p| p.number)
                    .collect::<Vec<_>>(),
                ctx.part_size,
                ctx.task.bytes_total,
            );
            drop(state);
            ctx.task
                .set_progress(
                    &ctx.inner.sink,
                    done.min(ctx.task.bytes_total),
                    UploadStatus::Uploading,
                )
                .await;
        }
        ctx.inner.persist_wake.notify_one();
    }
    Ok(uploaded)
}

async fn oss_multipart_upload(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
) -> Result<(), CoreError> {
    let host = oss_host(token, &session.bucket)?;
    let upload_id = oss_initiate_multipart(&inner.http, token, session, &host).await?;
    let part_size = cal_part_size(task.bytes_total);
    {
        let mut state = task.state.lock().await;
        state.upload_id = Some(upload_id.clone());
        state.part_size = Some(part_size);
        state.uploaded_parts.clear();
    }
    let part_count = task.bytes_total.div_ceil(part_size);
    let numbers: Vec<i32> = (1..=i64::try_from(part_count).unwrap_or(1) as i32).collect();
    let mut file = File::open(&task.local_path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    let uploaded = upload_selected_parts(
        &SelectedPartsCtx {
            inner,
            token,
            session,
            task,
            host: &host,
            upload_id: &upload_id,
            part_size,
        },
        &numbers,
        &mut file,
    )
    .await?;
    ensure_running(task)?;
    let etags: Vec<(i32, String)> = uploaded
        .into_iter()
        .map(|part| (part.number, part.etag))
        .collect();
    oss_complete_multipart(&inner.http, token, session, &host, &upload_id, &etags).await
}

/// 分片续传：列举远端分片并与本地记录合并，只补缺失分片后 complete。
/// ListParts 失败视为会话失效（返回 SessionGone，调用方回退全新上传）；
/// 补传失败原样返回错误——本 run 新传的分片已入续传态，下次重试继续。
pub(super) async fn try_resume_multipart(
    inner: &ManagerInner,
    token: &OssToken,
    session: &OssSession,
    task: &Arc<UploadTask>,
    upload_id: &str,
    part_size: u64,
    local_parts: &[UploadPart],
) -> Result<ResumeOutcome, CoreError> {
    let host = oss_host(token, &session.bucket)?;
    let remote_parts = match oss_list_parts(&inner.http, token, session, &host, upload_id).await {
        Ok(parts) => parts,
        Err(_) => return Ok(ResumeOutcome::SessionGone),
    };
    let merged = merge_parts(local_parts, &remote_parts);
    let merged_numbers: Vec<i32> = merged.iter().map(|part| part.number).collect();
    let done = uploaded_bytes_from_parts(&merged_numbers, part_size, task.bytes_total);
    task.set_progress(
        &inner.sink,
        done.min(task.bytes_total),
        UploadStatus::Uploading,
    )
    .await;

    let part_count = task.bytes_total.div_ceil(part_size);
    let missing: Vec<i32> = (1..=i64::try_from(part_count).unwrap_or(1) as i32)
        .filter(|number| !merged_numbers.contains(number))
        .collect();

    // 以 merged 为基准补传；complete 需要全部分片按号升序。
    let mut all_parts = merged;
    if !missing.is_empty() {
        let mut file = File::open(&task.local_path)
            .await
            .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
        let uploaded = upload_selected_parts(
            &SelectedPartsCtx {
                inner,
                token,
                session,
                task,
                host: &host,
                upload_id,
                part_size,
            },
            &missing,
            &mut file,
        )
        .await?;
        // 远端已确认的分片与本 run 新传的合并（新传已入 state，去重合入）。
        for part in uploaded {
            if !all_parts
                .iter()
                .any(|existing| existing.number == part.number)
            {
                all_parts.push(part);
            }
        }
        all_parts.sort_by_key(|part| part.number);
    }
    ensure_running(task)?;
    let etags: Vec<(i32, String)> = all_parts
        .into_iter()
        .map(|part| (part.number, part.etag))
        .collect();
    oss_complete_multipart(&inner.http, token, session, &host, upload_id, &etags).await?;
    Ok(ResumeOutcome::Completed)
}

async fn oss_initiate_multipart(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
) -> Result<String, CoreError> {
    let url = format!("https://{host}/{}?uploads", session.object);
    let resource = format!("/{}/{}?uploads", session.bucket, session.object);
    let response = oss_send(
        http,
        token,
        session,
        reqwest::Method::POST,
        &url,
        &resource,
        "",
        false,
        None,
    )
    .await?;
    if !response.status().is_success() {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let text = response.text().await.map_err(|_| CoreError::NETWORK)?;
    extract_xml_tag(&text, "UploadId").ok_or(CoreError::INVALID_RESPONSE)
}

/// 列举已上传分片（含分页）；任何失败原样返回 Err 由调用方决定回退。
async fn oss_list_parts(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
) -> Result<Vec<UploadPart>, CoreError> {
    let mut parts = Vec::new();
    let mut marker: Option<i64> = None;
    let resource = format!(
        "/{}/{}?uploadId={upload_id}",
        session.bucket, session.object
    );
    for _ in 0..100 {
        let query = match marker {
            Some(value) => {
                format!("uploadId={upload_id}&part-number-marker={value}&max-parts=1000")
            }
            None => format!("uploadId={upload_id}&max-parts=1000"),
        };
        let url = format!("https://{host}/{}?{query}", session.object);
        let response = oss_send(
            http,
            token,
            session,
            reqwest::Method::GET,
            &url,
            &resource,
            "",
            false,
            None,
        )
        .await?;
        if !response.status().is_success() {
            return Err(CoreError::UPSTREAM_REJECTED);
        }
        let text = response.text().await.map_err(|_| CoreError::NETWORK)?;
        parts.extend(parse_list_parts_xml(&text));
        match list_parts_truncated(&text) {
            Some(next) if next > 0 => marker = Some(next),
            _ => break,
        }
    }
    Ok(parts)
}

async fn oss_upload_part(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
    part_number: i32,
    body: &[u8],
) -> Result<String, CoreError> {
    let url = format!(
        "https://{host}/{}?partNumber={part_number}&uploadId={upload_id}",
        session.object
    );
    let resource = format!(
        "/{}/{}?partNumber={part_number}&uploadId={upload_id}",
        session.bucket, session.object
    );
    let response = oss_send(
        http,
        token,
        session,
        reqwest::Method::PUT,
        &url,
        &resource,
        "application/octet-stream",
        false,
        Some(body.to_vec()),
    )
    .await?;
    if !response.status().is_success() {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or(CoreError::INVALID_RESPONSE)?;
    Ok(etag)
}

async fn oss_complete_multipart(
    http: &HttpClient,
    token: &OssToken,
    session: &OssSession,
    host: &str,
    upload_id: &str,
    etags: &[(i32, String)],
) -> Result<(), CoreError> {
    let url = format!("https://{host}/{}?uploadId={upload_id}", session.object);
    let resource = format!(
        "/{}/{}?uploadId={upload_id}",
        session.bucket, session.object
    );
    let mut xml = String::from("<CompleteMultipartUpload>");
    for (number, etag) in etags {
        xml.push_str(&format!(
            "<Part><PartNumber>{number}</PartNumber><ETag>{etag}</ETag></Part>"
        ));
    }
    xml.push_str("</CompleteMultipartUpload>");

    let response = oss_send(
        http,
        token,
        session,
        reqwest::Method::POST,
        &url,
        &resource,
        "application/xml",
        true,
        Some(xml.into_bytes()),
    )
    .await?;
    verify_callback_response(response).await?;
    Ok(())
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let value = xml[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_parts_signature_includes_upload_id() {
        let upload_id = "upid-1";
        let resource = format!("/{}/{}?uploadId={upload_id}", "bkt", "obj");
        assert!(resource.contains("?uploadId=upid-1"));
        let headers = "x-oss-security-token:tok\n";
        let date = "Mon, 01 Jan 2024 00:00:00 GMT";
        let signed = oss_sign("secret", "GET", "", "", date, headers, &resource).unwrap();
        let legacy = format!("/{}/{}?uploadId", "bkt", "obj");
        let legacy_signed = oss_sign("secret", "GET", "", "", date, headers, &legacy).unwrap();
        assert_ne!(signed, legacy_signed);

        let source = include_str!("oss.rs");
        let start = source.find("async fn oss_list_parts(").unwrap();
        let body = &source[start..];
        let end = body.find("\nasync fn ").unwrap();
        let body = &body[..end];
        assert!(body.contains("?uploadId={upload_id}"));
        assert!(!body.contains("?uploadId\""));
    }

    #[test]
    fn parses_oss_callback_body() {
        let ok = parse_callback_body(r#"{"state":true,"data":{"pick_code":"PC1"}}"#).unwrap();
        assert_eq!(ok.as_deref(), Some("PC1"));
        let numeric_state = parse_callback_body(r#"{"state":1,"data":{}}"#).unwrap();
        assert_eq!(numeric_state, None);

        assert_eq!(
            parse_callback_body(r#"{"state":false,"data":{}}"#).unwrap_err(),
            CoreError::UPSTREAM_REJECTED
        );
        assert_eq!(
            parse_callback_body(r#"{"state":0,"data":{}}"#).unwrap_err(),
            CoreError::UPSTREAM_REJECTED
        );
        assert_eq!(
            parse_callback_body("").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        assert_eq!(
            parse_callback_body("not json").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn merges_parts_preferring_remote() {
        let local = vec![
            UploadPart {
                number: 1,
                etag: "L1".into(),
            },
            UploadPart {
                number: 3,
                etag: "L3".into(),
            },
        ];
        let remote = vec![
            UploadPart {
                number: 2,
                etag: "R2".into(),
            },
            UploadPart {
                number: 3,
                etag: "R3b".into(),
            },
        ];
        let merged = merge_parts(&local, &remote);
        assert_eq!(
            merged,
            vec![
                UploadPart {
                    number: 1,
                    etag: "L1".into()
                },
                UploadPart {
                    number: 2,
                    etag: "R2".into()
                },
                UploadPart {
                    number: 3,
                    etag: "R3b".into()
                },
            ]
        );
    }

    #[test]
    fn uploaded_bytes_respects_part_boundaries() {
        let total = 50u64;
        let part_size = 20u64;
        // 第 1/2/3 片已传：20 + 20 + 10 = 50（第 4 片越界记 0）
        assert_eq!(uploaded_bytes_from_parts(&[1, 2, 3], part_size, total), 50);
        assert_eq!(uploaded_bytes_from_parts(&[1, 2, 4], part_size, total), 40);
        assert_eq!(uploaded_bytes_from_parts(&[1], part_size, total), 20);
        assert_eq!(uploaded_bytes_from_parts(&[3], part_size, total), 10);
        assert_eq!(uploaded_bytes_from_parts(&[], part_size, total), 0);
        assert_eq!(uploaded_bytes_from_parts(&[0], part_size, total), 0);
    }

    #[test]
    fn parses_list_parts_xml_with_quoted_etags() {
        let xml = r#"<?xml version="1.0"?>
<ListPartsResult>
  <IsTruncated>true</IsTruncated>
  <NextPartNumberMarker>2</NextPartNumberMarker>
  <Part><PartNumber>1</PartNumber><ETag>"ABC123"</ETag><Size>100</Size></Part>
  <Part><PartNumber>2</PartNumber><ETag>"DEF456"</ETag><Size>50</Size></Part>
</ListPartsResult>"#;
        let parts = parse_list_parts_xml(xml);
        assert_eq!(
            parts,
            vec![
                UploadPart {
                    number: 1,
                    etag: "ABC123".into()
                },
                UploadPart {
                    number: 2,
                    etag: "DEF456".into()
                },
            ]
        );
        assert_eq!(list_parts_truncated(xml), Some(2));
        let last = r#"<ListPartsResult><IsTruncated>false</IsTruncated></ListPartsResult>"#;
        assert_eq!(list_parts_truncated(last), None);
    }

    #[test]
    fn part_size_and_oss_host_helpers() {
        assert_eq!(cal_part_size(1024), DEFAULT_PART_SIZE);
        assert!(cal_part_size(200 * 1024 * 1024) >= DEFAULT_PART_SIZE);
        let token = OssToken {
            endpoint: "https://oss-cn-shenzhen.aliyuncs.com".into(),
            access_key_id: "id".into(),
            access_key_secret: "secret".into(),
            security_token: "sts".into(),
        };
        assert_eq!(
            oss_host(&token, "mybucket").unwrap(),
            "mybucket.oss-cn-shenzhen.aliyuncs.com"
        );
    }
}

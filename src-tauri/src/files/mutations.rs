use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::http::{
    FILE_COPY_URL, FILE_DELETE_URL, FILE_MOVE_URL, FILE_UPDATE_URL, FOLDER_ADD_URL, HttpClient,
    read_envelope, unwrap_envelope,
};
use crate::json;

use super::download_source::{get_download_source, get_download_url};

const MAX_NAME_CHARS: usize = 255;
const MAX_NAME_BYTES: usize = 255;
pub(super) const MAX_WRITE_BATCH: usize = 1150;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedFolder {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedFile {
    pub name: String,
    pub starred: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemOutcome {
    pub id: String,
    pub ok: bool,
    pub error: Option<CoreError>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchMutationResult {
    pub outcomes: Vec<ItemOutcome>,
    /// 服务端返回了可核对的逐项结果时为 true；否则前端应刷新后自行核对，不得宣称全部成功。
    pub itemized: bool,
}

pub async fn create_folder(
    http: &HttpClient,
    access_token: &str,
    parent_id: &str,
    name: &str,
) -> Result<CreatedFolder, CoreError> {
    if !json::is_numeric_id(parent_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let name = validate_name(name)?;
    let response = http
        .post_form_authorized(
            FOLDER_ADD_URL,
            &[("pid", parent_id), ("file_name", name)],
            access_token,
        )
        .await?;
    parse_created_folder(&response)
}

pub async fn rename_file(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
    name: &str,
) -> Result<UpdatedFile, CoreError> {
    if !json::is_numeric_id(file_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let name = validate_name(name)?;
    let mut response = http
        .post_form_authorized(
            FILE_UPDATE_URL,
            &[("file_id", file_id), ("file_name", name)],
            access_token,
        )
        .await?;
    // 扩展名变更等操作会要求二次认证：按 sign_check 区间下载文件内容计算
    // SHA-1 后携带 sign_key/sign_val 重试一次（115-Desktop 同流程，
    // 见 docs/archive/analysis/write-ops.md 证据 #4）。
    if let Some((sign_key, sign_check)) = parse_update_auth(&response)? {
        let sign_val = download_range_sha1(http, access_token, file_id, &sign_check).await?;
        response = http
            .post_form_authorized(
                FILE_UPDATE_URL,
                &[
                    ("file_id", file_id),
                    ("file_name", name),
                    ("sign_key", sign_key.as_str()),
                    ("sign_val", sign_val.as_str()),
                ],
                access_token,
            )
            .await?;
        if parse_update_auth(&response)?.is_some() {
            return Err(CoreError::INVALID_RESPONSE);
        }
    }
    parse_updated_file(&response)
}

/// update 响应要求二次认证时返回 `(sign_key, sign_check)`；二者须同时存在。
fn parse_update_auth(value: &Value) -> Result<Option<(String, String)>, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let sign_key = match object.get("sign_key") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => return Ok(None),
    };
    let sign_check = match object.get("sign_check") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => return Ok(None),
    };
    Ok(Some((sign_key, sign_check)))
}

const SIGN_RANGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// 下载云端文件 sign_check 区间并计算 SHA-1（大写十六进制），
/// 供 rename 二次认证的 `sign_val` 使用。
async fn download_range_sha1(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
    sign_check: &str,
) -> Result<String, CoreError> {
    let (start, end) = crate::upload::parse_sign_check(sign_check)?;
    if end < start || end - start > 16 * 1024 * 1024 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let source = get_download_source(http, access_token, file_id).await?;
    let url = get_download_url(http, access_token, &source).await?;
    let range = format!("bytes={start}-{end}");
    let response = http
        .stream_client()
        .get(&url)
        .header("Range", &range)
        .timeout(SIGN_RANGE_TIMEOUT)
        .send()
        .await
        .map_err(|_| CoreError::NETWORK)?;
    if !response.status().is_success() {
        return Err(CoreError::UPSTREAM_REJECTED);
    }
    let body = response.bytes().await.map_err(|_| CoreError::NETWORK)?;
    if body.len() as u64 != end - start + 1 {
        return Err(CoreError::INVALID_RESPONSE);
    }
    use sha1::{Digest, Sha1};
    Ok(crate::json::hex_upper(&Sha1::digest(&body)))
}

pub async fn set_star(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
    starred: bool,
) -> Result<UpdatedFile, CoreError> {
    if !json::is_numeric_id(file_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let star = if starred { "1" } else { "0" };
    let response = http
        .post_form_authorized(
            FILE_UPDATE_URL,
            &[("file_id", file_id), ("star", star)],
            access_token,
        )
        .await?;
    parse_updated_file(&response)
}

async fn run_chunked_batch_mutation(
    http: &HttpClient,
    access_token: &str,
    url: &'static str,
    ids: &[String],
    chunk_size: usize,
    ids_key: &str,
    extra_params: &[(&str, &str)],
) -> Result<BatchMutationResult, CoreError> {
    let mut outcomes = Vec::with_capacity(ids.len());
    let mut itemized = true;
    for chunk in ids.chunks(chunk_size) {
        let joined = chunk.join(",");
        let mut form = Vec::with_capacity(extra_params.len() + 1);
        form.push((ids_key, joined.as_str()));
        form.extend_from_slice(extra_params);
        let response = http.post_form_authorized(url, &form, access_token).await?;
        let result = parse_batch_mutation(&response, chunk)?;
        itemized &= result.itemized;
        outcomes.extend(result.outcomes);
    }
    Ok(BatchMutationResult { outcomes, itemized })
}

pub async fn move_files(
    http: &HttpClient,
    access_token: &str,
    file_ids: &[String],
    target_folder_id: &str,
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(file_ids)?;
    if !json::is_numeric_id(target_folder_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    if ids.iter().any(|id| id == target_folder_id) {
        return Err(CoreError::INVALID_TARGET);
    }
    run_chunked_batch_mutation(
        http,
        access_token,
        FILE_MOVE_URL,
        &ids,
        MOVE_CHUNK,
        "file_ids",
        &[("to_cid", target_folder_id)],
    )
    .await
}

pub async fn copy_files(
    http: &HttpClient,
    access_token: &str,
    file_ids: &[String],
    target_folder_id: &str,
    deny_duplicate: bool,
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(file_ids)?;
    if !json::is_numeric_id(target_folder_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let nodupli = if deny_duplicate { "1" } else { "0" };
    run_chunked_batch_mutation(
        http,
        access_token,
        FILE_COPY_URL,
        &ids,
        COPY_CHUNK,
        "file_id",
        &[("pid", target_folder_id), ("nodupli", nodupli)],
    )
    .await
}

/// ufile/copy 的单次请求分块上限：115-Desktop 1.5.6 对超过 100 个
/// file_id 的复制按 100 分块（`len <= 100` 走单请求，否则
/// `range(0, len, 100)` + 切片），见 docs/temporary/rea-static-findings-2026-10-28.md。
const COPY_CHUNK: usize = 100;

/// ufile/delete 的单次请求分块上限（115-Desktop 证实为静默分块，
/// 与回收站接口 1150 的显式校验上限不同，见 docs/archive/analysis/write-ops.md）。
const DELETE_CHUNK: usize = 500;
/// ufile/move 的单次请求分块上限（同上）。
const MOVE_CHUNK: usize = 300;

pub async fn delete_files(
    http: &HttpClient,
    access_token: &str,
    file_ids: &[String],
    parent_id: &str,
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(file_ids)?;
    if !json::is_numeric_id(parent_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    run_chunked_batch_mutation(
        http,
        access_token,
        FILE_DELETE_URL,
        &ids,
        DELETE_CHUNK,
        "file_ids",
        &[("parent_id", parent_id)],
    )
    .await
}

fn validate_name(name: &str) -> Result<&str, CoreError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.chars().count() > MAX_NAME_CHARS
        || trimmed.len() > MAX_NAME_BYTES
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|ch| ch.is_control())
    {
        return Err(CoreError::INVALID_NAME);
    }
    Ok(trimmed)
}

pub(super) fn validate_id_batch(ids: &[String]) -> Result<Vec<String>, CoreError> {
    if ids.is_empty() || ids.len() > MAX_WRITE_BATCH {
        return Err(CoreError::INVALID_QUERY);
    }
    let mut unique = Vec::with_capacity(ids.len());
    for id in ids {
        if !json::is_numeric_id(id) {
            return Err(CoreError::INVALID_QUERY);
        }
        if !unique.iter().any(|seen| seen == id) {
            unique.push(id.clone());
        }
    }
    if unique.is_empty() {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(unique)
}

fn parse_created_folder(value: &Value) -> Result<CreatedFolder, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    Ok(CreatedFolder {
        id: json::id(object.get("file_id").ok_or(CoreError::INVALID_RESPONSE)?)?,
        name: json::string(object.get("file_name").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned(),
    })
}

fn parse_updated_file(value: &Value) -> Result<UpdatedFile, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let name = match object.get("file_name") {
        Some(value) => json::string(value)?.to_owned(),
        None => String::new(),
    };
    let starred = json::flag(object.get("star"))?;
    Ok(UpdatedFile { name, starred })
}

pub(super) fn unitemized_mutation(requested: &[String]) -> BatchMutationResult {
    BatchMutationResult {
        outcomes: requested
            .iter()
            .map(|id| ItemOutcome {
                id: id.clone(),
                ok: false,
                error: None,
            })
            .collect(),
        itemized: false,
    }
}

pub(super) fn parse_batch_mutation(
    value: &Value,
    requested: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    match data {
        Value::Array(items) if items.is_empty() => Ok(unitemized_mutation(requested)),
        Value::Array(items) => {
            let mut succeeded = Vec::new();
            for item in items {
                match item {
                    Value::String(text) if json::is_numeric_id(&text) => {
                        succeeded.push(text.clone())
                    }
                    Value::Number(number) => {
                        let Some(id) = number.as_u64() else {
                            return Err(CoreError::INVALID_RESPONSE);
                        };
                        succeeded.push(id.to_string());
                    }
                    Value::Object(object) => {
                        let id = object
                            .get("file_id")
                            .or_else(|| object.get("id"))
                            .or_else(|| object.get("fid"));
                        let Some(id) = id else {
                            return Err(CoreError::INVALID_RESPONSE);
                        };
                        succeeded.push(json::id(id)?);
                    }
                    _ => return Err(CoreError::INVALID_RESPONSE),
                }
            }
            Ok(itemized_from_success_ids(requested, &succeeded))
        }
        Value::Null => Ok(unitemized_mutation(requested)),
        _ => Err(CoreError::INVALID_RESPONSE),
    }
}

fn itemized_from_success_ids(requested: &[String], succeeded: &[String]) -> BatchMutationResult {
    let outcomes = requested
        .iter()
        .map(|id| {
            if succeeded.iter().any(|ok_id| ok_id == id) {
                ItemOutcome {
                    id: id.clone(),
                    ok: true,
                    error: None,
                }
            } else {
                ItemOutcome {
                    id: id.clone(),
                    ok: false,
                    error: Some(CoreError::UPSTREAM_REJECTED),
                }
            }
        })
        .collect();
    BatchMutationResult {
        outcomes,
        itemized: true,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parse_update_auth_detects_second_auth_pair() {
        let auth = parse_update_auth(&json!({
            "state": 1,
            "data": {
                "sign_key": "key",
                "sign_check": "10-20"
            }
        }))
        .unwrap();
        assert_eq!(auth, Some(("key".to_owned(), "10-20".to_owned())));

        let plain = parse_update_auth(&json!({
            "state": true,
            "data": { "file_name": "a.txt", "star": false }
        }))
        .unwrap();
        assert_eq!(plain, None);

        // 二者须同时存在；只有 sign_key 不触发二次认证。
        let half = parse_update_auth(&json!({
            "state": 1,
            "data": { "sign_key": "key" }
        }))
        .unwrap();
        assert_eq!(half, None);
    }

    #[test]
    fn validates_write_names_and_batches() {
        assert_eq!(validate_name("资料"), Ok("资料"));
        assert_eq!(validate_name("  资料  "), Ok("资料"));
        assert_eq!(validate_name(""), Err(CoreError::INVALID_NAME));
        assert_eq!(validate_name("a/b"), Err(CoreError::INVALID_NAME));
        assert_eq!(validate_name("a\\b"), Err(CoreError::INVALID_NAME));
        assert_eq!(
            validate_name(&"a".repeat(256)),
            Err(CoreError::INVALID_NAME)
        );
        assert_eq!(validate_id_batch(&[]), Err(CoreError::INVALID_QUERY));
        assert_eq!(
            validate_id_batch(&(0..1151).map(|n| n.to_string()).collect::<Vec<_>>()),
            Err(CoreError::INVALID_QUERY)
        );
        assert_eq!(
            validate_id_batch(&["1".into(), "1".into(), "2".into()]).unwrap(),
            vec!["1".to_owned(), "2".to_owned()]
        );
    }

    #[test]
    fn parses_created_and_updated_files() {
        let created = parse_created_folder(&json!({
            "state": true,
            "data": {"file_id": "12345678901234567890", "file_name": "新建"}
        }))
        .unwrap();
        assert_eq!(created.id, "12345678901234567890");
        assert_eq!(created.name, "新建");

        let updated = parse_updated_file(&json!({
            "state": true,
            "data": {"file_name": "改名", "star": "1"}
        }))
        .unwrap();
        assert_eq!(updated.name, "改名");
        assert!(updated.starred);
    }

    #[test]
    fn parses_batch_mutation_itemized_and_unverified() {
        let requested = vec!["11".to_owned(), "22".to_owned(), "33".to_owned()];
        let result =
            parse_batch_mutation(&json!({"state": true, "data": ["11", "33"]}), &requested)
                .unwrap();
        assert!(result.itemized);
        assert!(result.outcomes[0].ok);
        assert!(!result.outcomes[1].ok);
        assert_eq!(result.outcomes[1].error, Some(CoreError::UPSTREAM_REJECTED));
        assert!(result.outcomes[2].ok);

        let unverified =
            parse_batch_mutation(&json!({"state": true, "data": []}), &requested).unwrap();
        assert!(!unverified.itemized);
        assert!(
            unverified
                .outcomes
                .iter()
                .all(|item| !item.ok && item.error.is_none())
        );

        let null_data =
            parse_batch_mutation(&json!({"state": true, "data": null}), &requested).unwrap();
        assert!(!null_data.itemized);
    }
}

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;
use crate::http::{
    HttpClient, RECYCLE_DELETE_URL, RECYCLE_LIST_URL, RECYCLE_REVERT_URL, read_envelope,
    unwrap_envelope,
};
use crate::json;

use super::mutations::{
    BatchMutationResult, ItemOutcome, MAX_WRITE_BATCH, parse_batch_mutation, unitemized_mutation,
    validate_id_batch,
};

const MAX_RECYCLE_PAGE_SIZE: u32 = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleItem {
    pub id: String,
    pub name: String,
    pub is_directory: bool,
    pub size: u64,
    pub deleted_at: Option<i64>,
    pub parent_name: String,
    /// 原位置目录 ID（开放平台字段 `cid`）。缺失时前端不可跳转。
    pub parent_id: Option<String>,
    /// 还原状态：-1 还原中，0 正常。
    pub status: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecyclePage {
    pub items: Vec<RecycleItem>,
    pub count: u64,
    pub offset: u64,
    pub limit: u64,
    pub has_more: bool,
    pub password_protected: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleQuery {
    pub offset: u64,
    pub limit: u32,
}

impl RecycleQuery {
    fn validate(&self) -> Result<(), CoreError> {
        if self.limit == 0 || self.limit > MAX_RECYCLE_PAGE_SIZE {
            return Err(CoreError::INVALID_QUERY);
        }
        Ok(())
    }

    fn parameters(&self) -> Vec<(&'static str, String)> {
        vec![
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
        ]
    }
}

pub async fn list_recycle(
    http: &HttpClient,
    access_token: &str,
    query: &RecycleQuery,
) -> Result<RecyclePage, CoreError> {
    query.validate()?;
    let response = http
        .get_authorized(RECYCLE_LIST_URL, &query.parameters(), access_token)
        .await?;
    parse_recycle_page(&response, query)
}

pub async fn restore_recycle(
    http: &HttpClient,
    access_token: &str,
    tids: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(tids)?;
    let joined = ids.join(",");
    let response = http
        .post_form_authorized(
            RECYCLE_REVERT_URL,
            &[("tid", joined.as_str())],
            access_token,
        )
        .await?;
    parse_recycle_revert(&response, &ids)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreAllRecycleResult {
    /// 分页扫描发现的项目总数。
    pub discovered: u64,
    pub outcomes: Vec<ItemOutcome>,
    /// 所有批次都返回了可核对的逐项结果时为 true。
    pub itemized: bool,
}

/// 一键还原的扫描页数上限，防服务端分页异常导致无限循环。
const MAX_RECYCLE_RESTORE_ALL_PAGES: u32 = 500;

/// 一键还原全部回收站项目：分页拉取列表后按批量上限分批还原
/// （115-Desktop 同行为：分页请求列表并把所有文件恢复到原位置，
/// 见 docs/archive/analysis/recycle-bin.md）。
pub async fn restore_all_recycle(
    http: &HttpClient,
    access_token: &str,
) -> Result<RestoreAllRecycleResult, CoreError> {
    let mut seen = std::collections::HashSet::new();
    let mut tids = Vec::new();
    let mut offset = 0u64;
    let mut pages = 0u32;
    loop {
        let query = RecycleQuery {
            offset,
            limit: MAX_RECYCLE_PAGE_SIZE,
        };
        let page = list_recycle(http, access_token, &query).await?;
        if page.items.is_empty() {
            break;
        }
        pages += 1;
        offset += page.items.len() as u64;
        for item in &page.items {
            if seen.insert(item.id.clone()) {
                tids.push(item.id.clone());
            }
        }
        if !page.has_more {
            break;
        }
        if pages >= MAX_RECYCLE_RESTORE_ALL_PAGES {
            return Err(CoreError::INVALID_RESPONSE);
        }
    }
    let discovered = tids.len() as u64;
    let mut outcomes = Vec::new();
    let mut itemized = true;
    for chunk in tids.chunks(MAX_WRITE_BATCH) {
        let result = restore_recycle(http, access_token, chunk).await?;
        itemized &= result.itemized;
        outcomes.extend(result.outcomes);
    }
    Ok(RestoreAllRecycleResult {
        discovered,
        outcomes,
        itemized,
    })
}

pub async fn purge_recycle(
    http: &HttpClient,
    access_token: &str,
    tids: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(tids)?;
    let joined = ids.join(",");
    let response = http
        .post_form_authorized(
            RECYCLE_DELETE_URL,
            &[("tid", joined.as_str())],
            access_token,
        )
        .await?;
    parse_batch_mutation(&response, &ids)
}

/// 官方 `/open/rb/del` 在不传 `tid` 时清空回收站（蓝图与语雀开放文档一致）。
/// 注意：115-Desktop 1.5.6 从不走该用法——其开放客户端强制 `tid` 非空且 ≤1150，
/// 清空走 Cookie 接口（docs/archive/analysis/recycle-bin.md 证据 #6）；本函数保持未实测状态。
pub async fn empty_recycle(http: &HttpClient, access_token: &str) -> Result<(), CoreError> {
    let response = http
        .post_form_authorized(RECYCLE_DELETE_URL, &[], access_token)
        .await?;
    let _ = unwrap_envelope(read_envelope(&response)?)?;
    Ok(())
}

fn parse_recycle_revert(
    value: &Value,
    requested: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = match data {
        Value::Object(object) => object,
        Value::Null => return Ok(unitemized_mutation(requested)),
        _ => return Err(CoreError::INVALID_RESPONSE),
    };

    let mut outcomes = Vec::with_capacity(requested.len());
    for id in requested {
        match object.get(id) {
            Some(entry) => {
                let entry = json::object(entry)?;
                let ok = match entry.get("state") {
                    Some(Value::Bool(value)) => *value,
                    Some(Value::Number(number)) => match number.as_u64() {
                        Some(0) => false,
                        Some(1) => true,
                        _ => return Err(CoreError::INVALID_RESPONSE),
                    },
                    _ => return Err(CoreError::INVALID_RESPONSE),
                };
                outcomes.push(ItemOutcome {
                    id: id.clone(),
                    ok,
                    error: if ok {
                        None
                    } else {
                        Some(CoreError::UPSTREAM_REJECTED)
                    },
                });
            }
            None => outcomes.push(ItemOutcome {
                id: id.clone(),
                ok: false,
                error: Some(CoreError::UPSTREAM_REJECTED),
            }),
        }
    }
    Ok(BatchMutationResult {
        outcomes,
        itemized: true,
    })
}

fn parse_recycle_page(value: &Value, query: &RecycleQuery) -> Result<RecyclePage, CoreError> {
    let envelope = read_envelope(value)?;
    let data = unwrap_envelope(envelope)?;
    let object = json::object(&data)?;
    let offset = json::u64(object.get("offset").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let limit = json::u64(object.get("limit").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let count = json::u64(object.get("count").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let password_protected = json::flag(object.get("rb_pass"))?;
    if offset != query.offset || limit == 0 || limit > u64::from(MAX_RECYCLE_PAGE_SIZE) {
        return Err(CoreError::INVALID_RESPONSE);
    }

    let mut items = Vec::new();
    for (key, entry) in object {
        if matches!(key.as_str(), "offset" | "limit" | "count" | "rb_pass") {
            continue;
        }
        if !json::is_numeric_id(key) {
            return Err(CoreError::INVALID_RESPONSE);
        }
        items.push(parse_recycle_item(key, entry)?);
    }
    items.sort_by(|left, right| {
        right
            .deleted_at
            .cmp(&left.deleted_at)
            .then(left.id.cmp(&right.id))
    });
    if items.len() as u64 > limit || offset.saturating_add(items.len() as u64) > count {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let has_more = offset.saturating_add(items.len() as u64) < count;
    Ok(RecyclePage {
        items,
        count,
        offset,
        limit,
        has_more,
        password_protected,
    })
}

fn parse_recycle_item(key: &str, value: &Value) -> Result<RecycleItem, CoreError> {
    let object = json::object(value)?;
    let id = json::id(object.get("id").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if id != key {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let name =
        json::string(object.get("file_name").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let kind = json::u64(object.get("type").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let is_directory = match kind {
        1 => false,
        2 => true,
        _ => return Err(CoreError::INVALID_RESPONSE),
    };
    let size = if is_directory {
        0
    } else {
        json::u64(object.get("file_size").ok_or(CoreError::INVALID_RESPONSE)?)?
    };
    let deleted_at = json::optional_i64(object.get("dtime"))?;
    if deleted_at.is_some_and(|value| value < 0) {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let parent_name = json::optional_text(object.get("parent_name"))?;
    let parent_id = match object.get("cid") {
        None | Some(Value::Null) => None,
        Some(value) => match json::id(value) {
            Ok(id) => Some(id),
            Err(_) => match value {
                Value::String(text) if text.is_empty() => None,
                _ => return Err(CoreError::INVALID_RESPONSE),
            },
        },
    };
    let status = match object.get("status") {
        None => 0,
        Some(value) => json::i64(value)?,
    };
    // pick_code / thumb_url 故意不进入展示模型。
    Ok(RecycleItem {
        id,
        name,
        is_directory,
        size,
        deleted_at,
        parent_name,
        parent_id,
        status,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_recycle_page_without_secrets() {
        let query = RecycleQuery {
            offset: 0,
            limit: 30,
        };
        let page = parse_recycle_page(
            &json!({
                "state": true,
                "data": {
                    "offset": 0,
                    "limit": 30,
                    "count": "2",
                    "rb_pass": 0,
                    "111": {
                        "id": "111",
                        "file_name": "旧文件.txt",
                        "type": "1",
                        "file_size": "100",
                        "dtime": "1770000000",
                        "status": "0",
                        "parent_name": "资料",
                        "cid": "555",
                        "pick_code": "private-pick-code",
                        "thumb_url": "https://private.invalid/thumb"
                    },
                    "222": {
                        "id": "222",
                        "file_name": "旧目录",
                        "type": "2",
                        "file_size": "0",
                        "dtime": "1770000001",
                        "status": "-1",
                        "parent_name": "",
                        "cid": "0",
                        "pick_code": "private-pick-code-2"
                    }
                }
            }),
            &query,
        )
        .unwrap();
        assert_eq!(page.count, 2);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].id, "222");
        assert!(page.items[0].is_directory);
        assert_eq!(page.items[0].status, -1);
        assert_eq!(page.items[1].name, "旧文件.txt");
        assert_eq!(page.items[1].parent_id.as_deref(), Some("555"));
        assert_eq!(page.items[0].parent_id.as_deref(), Some("0"));
        assert!(!page.password_protected);
        let serialized = serde_json::to_value(&page).unwrap();
        assert!(!serialized.to_string().contains("private-pick-code"));
        assert!(!serialized.to_string().contains("private.invalid"));
    }

    #[test]
    fn rejects_recycle_item_with_mismatched_id() {
        let query = RecycleQuery {
            offset: 0,
            limit: 30,
        };
        assert_eq!(
            parse_recycle_page(
                &json!({
                    "state": true,
                    "data": {
                        "offset": 0,
                        "limit": 30,
                        "count": "1",
                        "rb_pass": 0,
                        "111": {
                            "id": "999",
                            "file_name": "x",
                            "type": "1",
                            "file_size": "1",
                            "dtime": "1",
                            "status": "0",
                            "parent_name": ""
                        }
                    }
                }),
                &query,
            )
            .unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn parses_recycle_revert_per_item() {
        let requested = vec!["111".to_owned(), "222".to_owned()];
        let result = parse_recycle_revert(
            &json!({
                "state": true,
                "data": {
                    "111": {"state": true, "error": "", "errno": 0},
                    "222": {"state": false, "error": "secret", "errno": 1}
                }
            }),
            &requested,
        )
        .unwrap();
        assert!(result.itemized);
        assert!(result.outcomes[0].ok);
        assert!(!result.outcomes[1].ok);
        assert_eq!(result.outcomes[1].error, Some(CoreError::UPSTREAM_REJECTED));
        let serialized = serde_json::to_value(&result).unwrap();
        assert!(!serialized.to_string().contains("secret"));
    }

    #[test]
    fn rejects_invalid_recycle_queries() {
        let mut query = RecycleQuery {
            offset: 0,
            limit: 0,
        };
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
        query.limit = 201;
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
    }
}

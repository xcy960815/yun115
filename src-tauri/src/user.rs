use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::http::{HttpClient, USER_INFO_URL, read_envelope, unwrap_envelope};
use crate::json;

/// 官方 `GET /open/user/info` 的只读展示模型。
///
/// 仅包含 Open API 文档/SDK 已确认字段：`user_id`、`user_name`、
/// `rt_space_info.all_use/all_total.size`、`vip_info.level_name`。
/// 不向前端暴露头像 URL 等未在设置页需要的字段。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInfo {
    /// 用户 ID，保持字符串以免前端精度丢失。
    pub user_id: String,
    /// 昵称；官方未返回或为空时为 `None`。
    pub user_name: Option<String>,
    /// 已用空间字节数；缺少 `rt_space_info` 时为 `None`。
    pub space_used: Option<u64>,
    /// 总空间字节数；缺少 `rt_space_info` 时为 `None`。
    pub space_total: Option<u64>,
    /// 会员等级名称；缺少或为空时为 `None`。
    pub vip_level_name: Option<String>,
}

pub async fn get_user_info(http: &HttpClient, access_token: &str) -> Result<UserInfo, CoreError> {
    let response = http
        .get_authorized(USER_INFO_URL, &[], access_token)
        .await?;
    parse_user_info(&response)
}

fn parse_user_info(value: &Value) -> Result<UserInfo, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;

    let user_id = json::id(object.get("user_id").ok_or(CoreError::INVALID_RESPONSE)?)?;

    let user_name = match object.get("user_name") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.is_empty() => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };

    let (space_used, space_total) = match object.get("rt_space_info") {
        None | Some(Value::Null) => (None, None),
        Some(space) => {
            let space_object = json::object(space)?;
            let used = parse_space_size(space_object.get("all_use"))?;
            let total = parse_space_size(space_object.get("all_total"))?;
            (used, total)
        }
    };

    let vip_level_name = match object.get("vip_info") {
        None | Some(Value::Null) => None,
        Some(vip) => {
            let vip_object = json::object(vip)?;
            match vip_object.get("level_name") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) if text.is_empty() => None,
                Some(Value::String(text)) => Some(text.clone()),
                Some(_) => return Err(CoreError::INVALID_RESPONSE),
            }
        }
    };

    Ok(UserInfo {
        user_id,
        user_name,
        space_used,
        space_total,
        vip_level_name,
    })
}

fn parse_space_size(value: Option<&Value>) -> Result<Option<u64>, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(entry) => {
            let object = json::object(entry)?;
            match object.get("size") {
                None | Some(Value::Null) => Ok(None),
                Some(size) => Ok(Some(json::u64(size)?)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_full_user_info_payload() {
        let value = json!({
            "state": 1,
            "data": {
                "user_id": 10001,
                "user_name": "测试昵称",
                "user_face_s": "https://example.invalid/s.png",
                "user_face_m": "https://example.invalid/m.png",
                "user_face_l": "https://example.invalid/l.png",
                "rt_space_info": {
                    "all_total": { "size": 1099511627776u64, "size_format": "1TB" },
                    "all_remain": { "size": 549755813888u64, "size_format": "512GB" },
                    "all_use": { "size": "549755813888", "size_format": "512GB" }
                },
                "vip_info": {
                    "level_name": "VIP",
                    "expire": 1893456000
                }
            }
        });

        let info = parse_user_info(&value).unwrap();
        assert_eq!(info.user_id, "10001");
        assert_eq!(info.user_name.as_deref(), Some("测试昵称"));
        assert_eq!(info.space_used, Some(549755813888));
        assert_eq!(info.space_total, Some(1099511627776));
        assert_eq!(info.vip_level_name.as_deref(), Some("VIP"));
    }

    #[test]
    fn accepts_missing_optional_blocks_without_inventing_values() {
        let value = json!({
            "state": true,
            "data": {
                "user_id": "42",
                "user_name": ""
            }
        });
        let info = parse_user_info(&value).unwrap();
        assert_eq!(info.user_id, "42");
        assert_eq!(info.user_name, None);
        assert_eq!(info.space_used, None);
        assert_eq!(info.space_total, None);
        assert_eq!(info.vip_level_name, None);
    }

    #[test]
    fn accepts_null_user_name_and_vip_level() {
        let value = json!({
            "state": 1,
            "data": {
                "user_id": "7",
                "user_name": null,
                "vip_info": { "level_name": null }
            }
        });
        let info = parse_user_info(&value).unwrap();
        assert_eq!(info.user_name, None);
        assert_eq!(info.vip_level_name, None);
    }

    #[test]
    fn rejects_missing_user_id() {
        let value = json!({
            "state": 1,
            "data": {
                "user_name": "x"
            }
        });
        assert_eq!(
            parse_user_info(&value).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }
}

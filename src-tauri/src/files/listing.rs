use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;
use crate::http::{
    FILE_INFO_URL, FILE_LIST_URL, FILE_SEARCH_URL, HttpClient, read_envelope, unwrap_envelope,
};
use crate::json;

const MAX_PAGE_SIZE: u32 = 1150;

#[derive(Clone, Copy, Debug, Deserialize)]
pub enum FileOrder {
    #[serde(rename = "file_name")]
    FileName,
    #[serde(rename = "file_size")]
    FileSize,
    #[serde(rename = "user_utime")]
    UserUtime,
}

impl FileOrder {
    fn api_value(self) -> &'static str {
        match self {
            Self::FileName => "file_name",
            Self::FileSize => "file_size",
            Self::UserUtime => "user_utime",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFilter {
    All,
    Document,
    Image,
    Video,
    Starred,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesQuery {
    pub folder_id: String,
    pub offset: u64,
    pub limit: u32,
    pub order: FileOrder,
    pub ascending: bool,
    pub filter: FileFilter,
}

impl FilesQuery {
    fn validate(&self) -> Result<(), CoreError> {
        if !json::is_numeric_id(&self.folder_id) || self.limit == 0 || self.limit > MAX_PAGE_SIZE {
            return Err(CoreError::INVALID_QUERY);
        }
        Ok(())
    }

    fn parameters(&self) -> Vec<(&'static str, String)> {
        let mut parameters = vec![
            ("cid", self.folder_id.clone()),
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
            ("o", self.order.api_value().to_owned()),
            ("asc", if self.ascending { "1" } else { "0" }.to_owned()),
            ("custom_order", "1".to_owned()),
            ("show_dir", "1".to_owned()),
            ("stdir", "1".to_owned()),
            ("cur", "1".to_owned()),
        ];
        match self.filter {
            FileFilter::All => {}
            FileFilter::Document => parameters.push(("type", "1".to_owned())),
            FileFilter::Image => parameters.push(("type", "2".to_owned())),
            FileFilter::Video => parameters.push(("type", "4".to_owned())),
            FileFilter::Starred => parameters.push(("star", "1".to_owned())),
        }
        parameters
    }
}

/// 官方 `/open/ufile/search` 查询。
///
/// 与 [`FilesQuery`] 的差异：按关键字检索而非目录列举；响应字段为完整名
///（`file_id`/`file_name`/…），且不返回面包屑 `path`。`offset + limit` 官方上限 10000。
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub keyword: String,
    /// 可选目录范围。空字符串表示不传 `cid`（全盘搜索）；否则须为数字 ID。
    #[serde(default)]
    pub folder_id: String,
    pub offset: u64,
    pub limit: u32,
    pub filter: FileFilter,
}

impl SearchQuery {
    const MAX_KEYWORD_CHARS: usize = 200;
    /// 官方：`offset + limit` 最大不超过 10000。
    const MAX_OFFSET_PLUS_LIMIT: u64 = 10_000;

    fn validate(&self) -> Result<(), CoreError> {
        let keyword = self.keyword.trim();
        if keyword.is_empty()
            || keyword.chars().count() > Self::MAX_KEYWORD_CHARS
            || self.limit == 0
            || self.limit > MAX_PAGE_SIZE
            || self.offset.saturating_add(u64::from(self.limit)) > Self::MAX_OFFSET_PLUS_LIMIT
        {
            return Err(CoreError::INVALID_QUERY);
        }
        if !self.folder_id.is_empty() && !json::is_numeric_id(&self.folder_id) {
            return Err(CoreError::INVALID_QUERY);
        }
        Ok(())
    }

    fn parameters(&self) -> Vec<(&'static str, String)> {
        let mut parameters = vec![
            ("search_value", self.keyword.trim().to_owned()),
            ("offset", self.offset.to_string()),
            ("limit", self.limit.to_string()),
        ];
        if !self.folder_id.is_empty() {
            parameters.push(("cid", self.folder_id.clone()));
        }
        // 搜索接口的类别筛选参数是 `fc`（115-Desktop 证实；列表接口才是 `type`，
        // 见 docs/archive/analysis/file-list.md 证据 #4/#5）。
        match self.filter {
            FileFilter::All | FileFilter::Starred => {}
            FileFilter::Document => parameters.push(("fc", "1".to_owned())),
            FileFilter::Image => parameters.push(("fc", "2".to_owned())),
            FileFilter::Video => parameters.push(("fc", "4".to_owned())),
        }
        parameters
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFile {
    pub id: String,
    pub name: String,
    pub is_directory: bool,
    pub size: u64,
    pub modified_at: Option<i64>,
    pub starred: bool,
    pub suffix: String,
    pub is_video: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudPath {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudPage {
    pub files: Vec<CloudFile>,
    pub path: Vec<CloudPath>,
    pub count: u64,
    pub offset: u64,
    pub limit: u64,
    pub has_more: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDetail {
    pub id: String,
    pub name: String,
    pub size: Option<u64>,
    pub is_directory: Option<bool>,
}

pub async fn list_files(
    http: &HttpClient,
    access_token: &str,
    query: &FilesQuery,
) -> Result<CloudPage, CoreError> {
    query.validate()?;
    let response = http
        .get_authorized(FILE_LIST_URL, &query.parameters(), access_token)
        .await?;
    parse_page(&response, query)
}

pub async fn search_files(
    http: &HttpClient,
    access_token: &str,
    query: &SearchQuery,
) -> Result<CloudPage, CoreError> {
    query.validate()?;
    let response = http
        .get_authorized(FILE_SEARCH_URL, &query.parameters(), access_token)
        .await?;
    parse_search_page(&response, query)
}

pub async fn get_file_detail(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
) -> Result<FileDetail, CoreError> {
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
    parse_detail(&response, file_id)
}

fn parse_page_common(
    value: &Value,
    expected_offset: u64,
    parse_item: fn(&Value) -> Result<CloudFile, CoreError>,
) -> Result<(&serde_json::Map<String, Value>, CloudPage), CoreError> {
    let object = json::object(value)?;
    let files_value = unwrap_envelope(read_envelope(value)?)?;
    let files = files_value
        .as_array()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .iter()
        .map(parse_item)
        .collect::<Result<Vec<_>, _>>()?;

    let count = json::req_u64(object, "count")?;
    let offset = json::req_u64(object, "offset")?;
    let limit = json::req_u64(object, "limit")?;
    if offset != expected_offset
        || limit == 0
        || limit > u64::from(MAX_PAGE_SIZE)
        || files.len() as u64 > limit
        || offset.saturating_add(files.len() as u64) > count
    {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let has_more = offset.saturating_add(files.len() as u64) < count;
    Ok((
        object,
        CloudPage {
            files,
            path: Vec::new(),
            count,
            offset,
            limit,
            has_more,
        },
    ))
}

fn parse_page(value: &Value, query: &FilesQuery) -> Result<CloudPage, CoreError> {
    let (object, mut page) = parse_page_common(value, query.offset, parse_file)?;
    page.path = object
        .get("path")
        .ok_or(CoreError::INVALID_RESPONSE)?
        .as_array()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .iter()
        .map(parse_path)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(page)
}

fn parse_search_page(value: &Value, query: &SearchQuery) -> Result<CloudPage, CoreError> {
    let (_, mut page) = parse_page_common(value, query.offset, parse_search_file)?;
    // 搜索接口不返回面包屑 path；前端在搜索态自行展示。
    // 下一页会越过官方 offset+limit 上限时不再续页。
    let next_offset = page.offset.saturating_add(page.files.len() as u64);
    page.has_more &= next_offset.saturating_add(page.limit) <= SearchQuery::MAX_OFFSET_PLUS_LIMIT;
    Ok(page)
}

struct CloudFileKeys {
    id: &'static str,
    parent_id: &'static str,
    name: &'static str,
    category: &'static str,
    size: &'static str,
    modified_at: &'static str,
    has_flags: bool,
}

const LIST_FILE_KEYS: CloudFileKeys = CloudFileKeys {
    id: "fid",
    parent_id: "pid",
    name: "fn",
    category: "fc",
    size: "fs",
    modified_at: "upt",
    has_flags: true,
};

const SEARCH_FILE_KEYS: CloudFileKeys = CloudFileKeys {
    id: "file_id",
    parent_id: "parent_id",
    name: "file_name",
    category: "file_category",
    size: "file_size",
    modified_at: "user_utime",
    has_flags: false,
};

fn parse_cloud_file(value: &Value, keys: &CloudFileKeys) -> Result<CloudFile, CoreError> {
    let object = json::object(value)?;
    let id = json::req_id(object, keys.id)?;
    json::req_id(object, keys.parent_id)?;
    let name = json::req_str(object, keys.name)?.to_owned();
    let is_directory = match json::req_u64(object, keys.category)? {
        0 => true,
        1 => false,
        _ => return Err(CoreError::INVALID_RESPONSE),
    };
    let size = if is_directory {
        0
    } else {
        json::req_u64(object, keys.size)?
    };
    let modified_at = json::optional_i64(object.get(keys.modified_at))?;
    if modified_at.is_some_and(|value| value < 0) {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let suffix = json::optional_text(object.get("ico"))?;
    let (starred, is_video) = if keys.has_flags {
        (
            json::flag(object.get("ism"))?,
            json::flag(object.get("isv"))?,
        )
    } else {
        (false, false)
    };

    Ok(CloudFile {
        id,
        name,
        is_directory,
        size,
        modified_at,
        starred,
        suffix,
        is_video,
    })
}

/// 搜索条目字段名与列表不同：`file_id`/`file_name`/`file_category`/…
/// 官方文档未给出星标与视频标记；缺失时按 false 处理。
fn parse_search_file(value: &Value) -> Result<CloudFile, CoreError> {
    parse_cloud_file(value, &SEARCH_FILE_KEYS)
}

fn parse_file(value: &Value) -> Result<CloudFile, CoreError> {
    parse_cloud_file(value, &LIST_FILE_KEYS)
}

fn parse_path(value: &Value) -> Result<CloudPath, CoreError> {
    let object = json::object(value)?;
    Ok(CloudPath {
        id: json::req_id(object, "cid")?,
        name: json::req_str(object, "name")?.to_owned(),
    })
}

fn parse_detail(value: &Value, requested_id: &str) -> Result<FileDetail, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    parse_detail_object(json::object(&data)?, requested_id)
}

pub(super) fn parse_detail_object(
    object: &serde_json::Map<String, Value>,
    requested_id: &str,
) -> Result<FileDetail, CoreError> {
    let id = json::req_id(object, "file_id")?;
    if id != requested_id {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let name = json::req_str(object, "file_name")?.to_owned();
    let size = if let Some(size) = object.get("file_size") {
        Some(json::u64(size)?)
    } else {
        json::optional_u64(object.get("size_byte"))?
    };
    let is_directory = match object.get("file_category") {
        None | Some(Value::Null) => None,
        Some(value) => match json::u64(value)? {
            0 => Some(true),
            1 => Some(false),
            _ => return Err(CoreError::INVALID_RESPONSE),
        },
    };
    Ok(FileDetail {
        id,
        name,
        size,
        is_directory,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn query() -> FilesQuery {
        FilesQuery {
            folder_id: "0".to_owned(),
            offset: 0,
            limit: 50,
            order: FileOrder::FileName,
            ascending: true,
            filter: FileFilter::All,
        }
    }

    fn sample_page() -> Value {
        json!({
            "state": true,
            "data": [
                {
                    "fid": "12345678901234567890",
                    "pid": "0",
                    "fc": "0",
                    "fn": "资料",
                    "upt": 1770000000,
                    "ism": "1"
                },
                {
                    "fid": "98765432109876543210",
                    "pid": "0",
                    "fc": "1",
                    "fn": "记录.txt",
                    "fs": 1024,
                    "upt": 1770000001,
                    "ism": "0",
                    "ico": "txt",
                    "isv": "0",
                    "pc": "private-pick-code",
                    "thumb": "https://private.invalid/image?token=private"
                }
            ],
            "count": 2,
            "offset": 0,
            "limit": 50,
            "path": [{"cid": 0, "name": "根目录"}]
        })
    }

    #[test]
    fn builds_official_list_parameters() {
        let mut query = query();
        query.filter = FileFilter::Video;
        query.ascending = false;
        let parameters = query.parameters();
        assert_eq!(
            parameters,
            vec![
                ("cid", "0".to_owned()),
                ("offset", "0".to_owned()),
                ("limit", "50".to_owned()),
                ("o", "file_name".to_owned()),
                ("asc", "0".to_owned()),
                ("custom_order", "1".to_owned()),
                ("show_dir", "1".to_owned()),
                ("stdir", "1".to_owned()),
                ("cur", "1".to_owned()),
                ("type", "4".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_page_and_preserves_long_ids() {
        let page = parse_page(&sample_page(), &query()).unwrap();
        assert_eq!(page.files.len(), 2);
        assert_eq!(page.files[0].id, "12345678901234567890");
        assert!(page.files[0].is_directory);
        assert_eq!(page.files[1].size, 1024);
        assert_eq!(page.path[0].name, "根目录");
        assert_eq!(page.count, 2);
        assert!(!page.has_more);

        let serialized = serde_json::to_value(&page).unwrap();
        assert!(!serialized.to_string().contains("private-pick-code"));
        assert!(!serialized.to_string().contains("private.invalid"));
    }

    #[test]
    fn handles_empty_directory_and_page_bounds() {
        let empty = json!({
            "state": 1,
            "data": [],
            "count": 0,
            "offset": 0,
            "limit": 50,
            "path": [{"cid": "0", "name": "根目录"}]
        });
        let page = parse_page(&empty, &query()).unwrap();
        assert!(page.files.is_empty());
        assert!(!page.has_more);

        let mut wrong_offset = query();
        wrong_offset.offset = 20;
        assert_eq!(
            parse_page(&sample_page(), &wrong_offset).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn rejects_invalid_queries() {
        let mut query = query();
        query.folder_id = "-1".to_owned();
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
        query.folder_id = "0".to_owned();
        query.limit = 0;
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
        query.limit = 1151;
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
    }

    fn search_query() -> SearchQuery {
        SearchQuery {
            keyword: "资料".to_owned(),
            folder_id: String::new(),
            offset: 0,
            limit: 20,
            filter: FileFilter::All,
        }
    }

    fn sample_search_page() -> Value {
        json!({
            "state": true,
            "data": [
                {
                    "file_id": "12345678901234567890",
                    "user_id": "10001",
                    "sha1": "",
                    "file_name": "资料合集",
                    "file_size": "0",
                    "user_ptime": "1770000000",
                    "user_utime": "1770000000",
                    "pick_code": "private-pick-code",
                    "parent_id": "0",
                    "area_id": "1",
                    "is_private": 0,
                    "file_category": "0",
                    "ico": ""
                },
                {
                    "file_id": "98765432109876543210",
                    "user_id": "10001",
                    "sha1": "0123456789abcdef0123456789abcdef01234567",
                    "file_name": "会议记录.txt",
                    "file_size": "2048",
                    "user_ptime": "1770000001",
                    "user_utime": "1770000002",
                    "pick_code": "private-pick-code-2",
                    "parent_id": "12345678901234567890",
                    "area_id": "1",
                    "is_private": 0,
                    "file_category": "1",
                    "ico": "txt"
                }
            ],
            "count": 2,
            "limit": 20,
            "offset": 0
        })
    }

    #[test]
    fn builds_official_search_parameters() {
        let mut query = search_query();
        query.folder_id = "42".to_owned();
        query.filter = FileFilter::Video;
        query.limit = 50;
        assert_eq!(
            query.parameters(),
            vec![
                ("search_value", "资料".to_owned()),
                ("offset", "0".to_owned()),
                ("limit", "50".to_owned()),
                ("cid", "42".to_owned()),
                ("fc", "4".to_owned()),
            ]
        );
    }

    #[test]
    fn omits_cid_when_folder_id_empty() {
        let query = search_query();
        assert_eq!(
            query.parameters(),
            vec![
                ("search_value", "资料".to_owned()),
                ("offset", "0".to_owned()),
                ("limit", "20".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_search_page_without_path_or_secrets() {
        let page = parse_search_page(&sample_search_page(), &search_query()).unwrap();
        assert_eq!(page.files.len(), 2);
        assert!(page.files[0].is_directory);
        assert_eq!(page.files[0].id, "12345678901234567890");
        assert_eq!(page.files[1].size, 2048);
        assert_eq!(page.files[1].suffix, "txt");
        assert!(!page.files[1].starred);
        assert!(!page.files[1].is_video);
        assert!(page.path.is_empty());
        assert_eq!(page.count, 2);
        assert!(!page.has_more);

        let serialized = serde_json::to_value(&page).unwrap();
        assert!(!serialized.to_string().contains("private-pick-code"));
        assert!(!serialized.to_string().contains("sha1"));
        assert!(!serialized.to_string().contains("0123456789abcdef"));
    }

    #[test]
    fn search_has_more_stops_before_offset_cap() {
        let mut query = search_query();
        query.offset = 9950;
        query.limit = 50;
        let page = json!({
            "state": true,
            "data": [{
                "file_id": "1",
                "parent_id": "0",
                "file_name": "a",
                "file_category": 0
            }],
            "count": 20_000,
            "limit": 50,
            "offset": 9950
        });
        let parsed = parse_search_page(&page, &query).unwrap();
        assert!(!parsed.has_more);
    }

    #[test]
    fn rejects_invalid_search_queries() {
        let mut query = search_query();
        query.keyword = "   ".to_owned();
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));

        query = search_query();
        query.keyword = "a".repeat(201);
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));

        query = search_query();
        query.folder_id = "-1".to_owned();
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));

        query = search_query();
        query.limit = 0;
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));

        query = search_query();
        query.offset = 9990;
        query.limit = 20;
        assert_eq!(query.validate(), Err(CoreError::INVALID_QUERY));
    }

    #[test]
    fn rejects_search_page_with_wrong_offset() {
        let mut query = search_query();
        query.offset = 20;
        assert_eq!(
            parse_search_page(&sample_search_page(), &query).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn parses_detail_without_sensitive_fields() {
        let response = json!({
            "state": true,
            "data": {
                "file_id": "98765432109876543210",
                "file_name": "记录.txt",
                "file_size": 1024,
                "pick_code": "private-pick-code",
                "sha1": "0123456789abcdef0123456789abcdef01234567"
            }
        });
        let detail = parse_detail(&response, "98765432109876543210").unwrap();
        assert_eq!(detail.name, "记录.txt");
        assert_eq!(detail.size, Some(1024));
        let serialized = serde_json::to_value(&detail).unwrap();
        assert!(!serialized.to_string().contains("private-pick-code"));
        assert!(!serialized.to_string().contains("sha1"));
        assert_eq!(detail.is_directory, None);
    }

    #[test]
    fn parses_detail_file_category() {
        let base = json!({
            "state": true,
            "data": {
                "file_id": "98765432109876543210",
                "file_name": "记录.txt",
                "file_size": 1024
            }
        });
        let mut directory = base.clone();
        directory["data"]["file_category"] = json!(0);
        assert_eq!(
            parse_detail(&directory, "98765432109876543210")
                .unwrap()
                .is_directory,
            Some(true)
        );
        let mut file = base.clone();
        file["data"]["file_category"] = json!(1);
        assert_eq!(
            parse_detail(&file, "98765432109876543210")
                .unwrap()
                .is_directory,
            Some(false)
        );
        assert_eq!(
            parse_detail(&base, "98765432109876543210")
                .unwrap()
                .is_directory,
            None
        );
        let mut absent = base.clone();
        absent["data"]["file_category"] = json!(null);
        assert_eq!(
            parse_detail(&absent, "98765432109876543210")
                .unwrap()
                .is_directory,
            None
        );
        let mut invalid = base.clone();
        invalid["data"]["file_category"] = json!(2);
        assert_eq!(
            parse_detail(&invalid, "98765432109876543210").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[test]
    fn rejects_mismatched_detail_id() {
        let response = json!({
            "state": true,
            "data": {"file_id": "1", "file_name": "记录.txt"}
        });
        assert_eq!(
            parse_detail(&response, "2").unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }
}

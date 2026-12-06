use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::CoreError;
use crate::http::{
    DOWNLOAD_URL_URL, FILE_COPY_URL, FILE_DELETE_URL, FILE_INFO_URL, FILE_LIST_URL, FILE_MOVE_URL,
    FILE_SEARCH_URL, FILE_UPDATE_URL, FOLDER_ADD_URL, HttpClient, RECYCLE_DELETE_URL,
    RECYCLE_LIST_URL, RECYCLE_REVERT_URL, read_envelope, unwrap_envelope,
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
        if !is_id(&self.folder_id) || self.limit == 0 || self.limit > MAX_PAGE_SIZE {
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
        if !self.folder_id.is_empty() && !is_id(&self.folder_id) {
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
    if !is_id(file_id) {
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
    if !is_id(file_id) {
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
    let detail = parse_detail_shape(value, requested_id)?;
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let pick_code =
        json::string(object.get("pick_code").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let sha1 = parse_sha1(json::string(
        object.get("sha1").ok_or(CoreError::INVALID_RESPONSE)?,
    )?)?;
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
        let url_text = json::string(url_object.get("url").ok_or(CoreError::INVALID_RESPONSE)?)?;
        validate_https_url(url_text)?;
        return Ok(url_text.to_owned());
    }
    Err(CoreError::INVALID_RESPONSE)
}

fn validate_https_url(url_text: &str) -> Result<Url, CoreError> {
    let url = Url::parse(url_text).map_err(|_| CoreError::INVALID_RESPONSE)?;
    match url.scheme() == "https" && url.host_str().is_some_and(|host| !host.is_empty()) {
        true => Ok(url),
        false => Err(CoreError::INVALID_RESPONSE),
    }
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
            "s" if single_speed.is_none() => {
                single_speed = Some(parse_decimal_u64(&value)?);
            }
            "c" if task_threads.is_none() => {
                task_threads = Some(parse_decimal_u32(&value)?);
            }
            "us" if total_speed.is_none() => {
                total_speed = Some(parse_decimal_u64(&value)?);
            }
            "uc" if total_threads.is_none() => {
                total_threads = Some(parse_decimal_u32(&value)?);
            }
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

fn parse_decimal_u64(text: &str) -> Result<u64, CoreError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CoreError::SPEED_INFO_MISSING);
    }
    text.parse::<u64>()
        .map_err(|_| CoreError::SPEED_INFO_MISSING)
}

fn parse_decimal_u32(text: &str) -> Result<u32, CoreError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CoreError::SPEED_INFO_MISSING);
    }
    text.parse::<u32>()
        .map_err(|_| CoreError::SPEED_INFO_MISSING)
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
    if !is_id(file_id) {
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

fn parse_page(value: &Value, query: &FilesQuery) -> Result<CloudPage, CoreError> {
    let object = json::object(value)?;
    let files_value = unwrap_envelope(read_envelope(value)?)?;
    let files = files_value
        .as_array()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .iter()
        .map(parse_file)
        .collect::<Result<Vec<_>, _>>()?;

    let count = json::u64(object.get("count").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let offset = json::u64(object.get("offset").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let limit = json::u64(object.get("limit").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if offset != query.offset
        || limit == 0
        || limit > u64::from(MAX_PAGE_SIZE)
        || files.len() as u64 > limit
        || offset.saturating_add(files.len() as u64) > count
    {
        return Err(CoreError::INVALID_RESPONSE);
    }

    let path = object
        .get("path")
        .ok_or(CoreError::INVALID_RESPONSE)?
        .as_array()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .iter()
        .map(parse_path)
        .collect::<Result<Vec<_>, _>>()?;

    let has_more = offset.saturating_add(files.len() as u64) < count;
    Ok(CloudPage {
        files,
        path,
        count,
        offset,
        limit,
        has_more,
    })
}

fn parse_search_page(value: &Value, query: &SearchQuery) -> Result<CloudPage, CoreError> {
    let object = json::object(value)?;
    let files_value = unwrap_envelope(read_envelope(value)?)?;
    let files = files_value
        .as_array()
        .ok_or(CoreError::INVALID_RESPONSE)?
        .iter()
        .map(parse_search_file)
        .collect::<Result<Vec<_>, _>>()?;

    let count = json::u64(object.get("count").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let offset = json::u64(object.get("offset").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let limit = json::u64(object.get("limit").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if offset != query.offset
        || limit == 0
        || limit > u64::from(MAX_PAGE_SIZE)
        || files.len() as u64 > limit
        || offset.saturating_add(files.len() as u64) > count
    {
        return Err(CoreError::INVALID_RESPONSE);
    }

    // 搜索接口不返回面包屑 path；前端在搜索态自行展示。
    // 下一页会越过官方 offset+limit 上限时不再续页。
    let next_offset = offset.saturating_add(files.len() as u64);
    let has_more = next_offset < count
        && next_offset.saturating_add(limit) <= SearchQuery::MAX_OFFSET_PLUS_LIMIT;
    Ok(CloudPage {
        files,
        path: Vec::new(),
        count,
        offset,
        limit,
        has_more,
    })
}

/// 搜索条目字段名与列表不同：`file_id`/`file_name`/`file_category`/…
/// 官方文档未给出星标与视频标记；缺失时按 false 处理。
fn parse_search_file(value: &Value) -> Result<CloudFile, CoreError> {
    let object = json::object(value)?;
    let id = json::id(object.get("file_id").ok_or(CoreError::INVALID_RESPONSE)?)?;
    json::id(object.get("parent_id").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let name =
        json::string(object.get("file_name").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let category = json::u64(
        object
            .get("file_category")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )?;
    let is_directory = match category {
        0 => true,
        1 => false,
        _ => return Err(CoreError::INVALID_RESPONSE),
    };
    let size = if is_directory {
        0
    } else {
        json::u64(object.get("file_size").ok_or(CoreError::INVALID_RESPONSE)?)?
    };
    let modified_at = json::optional_i64(object.get("user_utime"))?;
    if modified_at.is_some_and(|value| value < 0) {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let suffix = json::optional_text(object.get("ico"))?;
    // pick_code / sha1 / user_id 等敏感或无关字段故意不读入展示模型。

    Ok(CloudFile {
        id,
        name,
        is_directory,
        size,
        modified_at,
        starred: false,
        suffix,
        is_video: false,
    })
}

fn parse_file(value: &Value) -> Result<CloudFile, CoreError> {
    let object = json::object(value)?;
    let id = json::id(object.get("fid").ok_or(CoreError::INVALID_RESPONSE)?)?;
    json::id(object.get("pid").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let name = json::string(object.get("fn").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
    let category = json::u64(object.get("fc").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let is_directory = match category {
        0 => true,
        1 => false,
        _ => return Err(CoreError::INVALID_RESPONSE),
    };
    let size = if is_directory {
        0
    } else {
        json::u64(object.get("fs").ok_or(CoreError::INVALID_RESPONSE)?)?
    };
    let modified_at = json::optional_i64(object.get("upt"))?;
    if modified_at.is_some_and(|value| value < 0) {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let starred = json::flag(object.get("ism"))?;
    let suffix = json::optional_text(object.get("ico"))?;
    let is_video = json::flag(object.get("isv"))?;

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

fn parse_path(value: &Value) -> Result<CloudPath, CoreError> {
    let object = json::object(value)?;
    Ok(CloudPath {
        id: json::id(object.get("cid").ok_or(CoreError::INVALID_RESPONSE)?)?,
        name: json::string(object.get("name").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned(),
    })
}

fn parse_detail(value: &Value, requested_id: &str) -> Result<FileDetail, CoreError> {
    let detail = parse_detail_shape(value, requested_id)?;
    Ok(FileDetail {
        id: detail.id,
        name: detail.name,
        size: detail.size,
        is_directory: detail.is_directory,
    })
}

/// get_info 响应中的通用字段；下载信息在此基础上补充 pick_code 与 SHA-1。
struct DetailShape {
    id: String,
    name: String,
    size: Option<u64>,
    is_directory: Option<bool>,
}

fn parse_detail_shape(value: &Value, requested_id: &str) -> Result<DetailShape, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let id = json::id(object.get("file_id").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if id != requested_id {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let name =
        json::string(object.get("file_name").ok_or(CoreError::INVALID_RESPONSE)?)?.to_owned();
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
    Ok(DetailShape {
        id,
        name,
        size,
        is_directory,
    })
}

const MAX_NAME_CHARS: usize = 255;
const MAX_NAME_BYTES: usize = 255;
const MAX_WRITE_BATCH: usize = 1150;
const MAX_RECYCLE_PAGE_SIZE: u32 = 200;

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

pub async fn create_folder(
    http: &HttpClient,
    access_token: &str,
    parent_id: &str,
    name: &str,
) -> Result<CreatedFolder, CoreError> {
    if !is_id(parent_id) {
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
    if !is_id(file_id) {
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
    Ok(crate::upload::hex_upper(&Sha1::digest(&body)))
}

pub async fn set_star(
    http: &HttpClient,
    access_token: &str,
    file_id: &str,
    starred: bool,
) -> Result<UpdatedFile, CoreError> {
    if !is_id(file_id) {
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

pub async fn move_files(
    http: &HttpClient,
    access_token: &str,
    file_ids: &[String],
    target_folder_id: &str,
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(file_ids)?;
    if !is_id(target_folder_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    if ids.iter().any(|id| id == target_folder_id) {
        return Err(CoreError::INVALID_TARGET);
    }
    let mut outcomes = Vec::with_capacity(ids.len());
    let mut itemized = true;
    for chunk in ids.chunks(MOVE_CHUNK) {
        let joined = chunk.join(",");
        let response = http
            .post_form_authorized(
                FILE_MOVE_URL,
                &[("file_ids", joined.as_str()), ("to_cid", target_folder_id)],
                access_token,
            )
            .await?;
        let result = parse_batch_mutation(&response, chunk)?;
        itemized &= result.itemized;
        outcomes.extend(result.outcomes);
    }
    Ok(BatchMutationResult { outcomes, itemized })
}

pub async fn copy_files(
    http: &HttpClient,
    access_token: &str,
    file_ids: &[String],
    target_folder_id: &str,
    deny_duplicate: bool,
) -> Result<BatchMutationResult, CoreError> {
    let ids = validate_id_batch(file_ids)?;
    if !is_id(target_folder_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let nodupli = if deny_duplicate { "1" } else { "0" };
    let mut outcomes = Vec::with_capacity(ids.len());
    let mut itemized = true;
    for chunk in ids.chunks(COPY_CHUNK) {
        let joined = chunk.join(",");
        let response = http
            .post_form_authorized(
                FILE_COPY_URL,
                &[
                    ("pid", target_folder_id),
                    ("file_id", joined.as_str()),
                    ("nodupli", nodupli),
                ],
                access_token,
            )
            .await?;
        let result = parse_batch_mutation(&response, chunk)?;
        itemized &= result.itemized;
        outcomes.extend(result.outcomes);
    }
    Ok(BatchMutationResult { outcomes, itemized })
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
    if !is_id(parent_id) {
        return Err(CoreError::INVALID_QUERY);
    }
    let mut outcomes = Vec::with_capacity(ids.len());
    let mut itemized = true;
    for chunk in ids.chunks(DELETE_CHUNK) {
        let joined = chunk.join(",");
        let response = http
            .post_form_authorized(
                FILE_DELETE_URL,
                &[("file_ids", joined.as_str()), ("parent_id", parent_id)],
                access_token,
            )
            .await?;
        let result = parse_batch_mutation(&response, chunk)?;
        itemized &= result.itemized;
        outcomes.extend(result.outcomes);
    }
    Ok(BatchMutationResult { outcomes, itemized })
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

fn validate_id_batch(ids: &[String]) -> Result<Vec<String>, CoreError> {
    if ids.is_empty() || ids.len() > MAX_WRITE_BATCH {
        return Err(CoreError::INVALID_QUERY);
    }
    let mut unique = Vec::with_capacity(ids.len());
    for id in ids {
        if !is_id(id) {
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

fn parse_batch_mutation(
    value: &Value,
    requested: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    match data {
        Value::Array(items) if items.is_empty() => Ok(BatchMutationResult {
            outcomes: requested
                .iter()
                .map(|id| ItemOutcome {
                    id: id.clone(),
                    ok: false,
                    error: None,
                })
                .collect(),
            itemized: false,
        }),
        Value::Array(items) => {
            let mut succeeded = Vec::new();
            for item in items {
                match item {
                    Value::String(text) if is_id(&text) => succeeded.push(text.clone()),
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
        Value::Null => Ok(BatchMutationResult {
            outcomes: requested
                .iter()
                .map(|id| ItemOutcome {
                    id: id.clone(),
                    ok: false,
                    error: None,
                })
                .collect(),
            itemized: false,
        }),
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

fn parse_recycle_revert(
    value: &Value,
    requested: &[String],
) -> Result<BatchMutationResult, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = match data {
        Value::Object(object) => object,
        Value::Null => {
            return Ok(BatchMutationResult {
                outcomes: requested
                    .iter()
                    .map(|id| ItemOutcome {
                        id: id.clone(),
                        ok: false,
                        error: None,
                    })
                    .collect(),
                itemized: false,
            });
        }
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
        if !is_id(key) {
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

fn is_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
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

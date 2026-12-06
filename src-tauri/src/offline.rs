//! 官方 Open API 云下载 / 离线任务。
//!
//! 端点、参数与状态取值已对照 115-Desktop 1.5.6 编译产物核实
//! （`app.cpython-311-darwin.so`，SHA-256 42d09752…；证据与置信级别见
//! docs/archive/analysis/offline-tasks.md）。7 个 `/open/offline/` 端点与原应用一致；
//! 任务状态 -1/0/1/2 的映射由原应用筛选字典（0x3b52768）证实。
//! BT/种子：`/open/offline/torrent` + `/open/offline/add_task_bt` 需要网盘内
//! 种子文件的 `pick_code` 与 `torrent_sha1`；二者只在本 crate 内流转，不进入 IPC 展示层。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;
use crate::files::{self, DownloadSource};
use crate::http::{
    HttpClient, OFFLINE_ADD_BT_URL, OFFLINE_ADD_URLS_URL, OFFLINE_CLEAR_URL, OFFLINE_DELETE_URL,
    OFFLINE_LIST_URL, OFFLINE_QUOTA_URL, OFFLINE_TORRENT_URL, read_envelope, unwrap_envelope,
};
use crate::json;

/// 单页最多展示任务数由服务端决定；客户端只校验页码。
const MAX_OFFLINE_PAGE: u32 = 1000;
/// 每个开放平台请求最多 100 条；用户输入可拆成多批顺序提交。
const ADD_URLS_BATCH_SIZE: usize = 100;

/// `POST /open/offline/clear_task` 的 `flag`（0–5）。
/// 语义对照 115-Desktop 1.5.6（`app.cpython-311-darwin.so` 内 choices 表，
/// 文件偏移 0x3acf2b9，证据见 docs/archive/analysis/offline-tasks.md）：
/// 0 已完成（不删源文件）；1 全部（不删源文件）；2 失败；3 进行中；
/// 4 已完成（删除源文件）；5 全部（删除源文件）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OfflineClearFlag {
    Done = 0,
    All = 1,
    Failed = 2,
    InProgress = 3,
    DoneWithFile = 4,
    AllWithFile = 5,
}

impl OfflineClearFlag {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "0",
            Self::All => "1",
            Self::Failed => "2",
            Self::InProgress => "3",
            Self::DoneWithFile => "4",
            Self::AllWithFile => "5",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineListQuery {
    pub page: u32,
}

impl OfflineListQuery {
    fn validate(&self) -> Result<(), CoreError> {
        if self.page == 0 || self.page > MAX_OFFLINE_PAGE {
            return Err(CoreError::INVALID_QUERY);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTask {
    pub info_hash: String,
    pub name: String,
    pub size: u64,
    /// 下载进度 0–100；服务端字段名 `percentDone`（原应用表格读取，已证实）。
    pub percent_done: f64,
    /// -1 失败；0 分配中；1 进行中；2 已完成（原应用筛选字典 0x3b52768 证实）。
    pub status: i32,
    pub url: String,
    pub add_time: Option<i64>,
    pub last_update: Option<i64>,
    pub file_id: Option<String>,
    pub wp_path_id: Option<String>,
    pub is_directory: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTaskPage {
    pub page: u32,
    pub page_count: u32,
    pub count: u64,
    pub tasks: Vec<OfflineTask>,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineQuota {
    pub count: u64,
    pub used: u64,
    pub surplus: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineUrlsRequest {
    pub urls: Vec<String>,
    /// 保存目录 ID；空或省略时用根目录 `"0"`。
    pub wp_path_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AddOfflineUrlStatus {
    Added,
    Failed,
    /// 请求已发出，但响应不足以确认是否创建；不得自动重发。
    Unconfirmed,
    NotSubmitted,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineUrlOutcome {
    pub url: String,
    pub status: AddOfflineUrlStatus,
    pub info_hash: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineUrlsResult {
    pub outcomes: Vec<AddOfflineUrlOutcome>,
    /// 请求/响应错误会停止后续批次，已取得的结果仍完整返回。
    pub error: Option<CoreError>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOfflineTaskRequest {
    pub info_hash: String,
    pub delete_source_file: bool,
}

pub async fn list_offline_tasks(
    http: &HttpClient,
    access_token: &str,
    query: &OfflineListQuery,
) -> Result<OfflineTaskPage, CoreError> {
    query.validate()?;
    let response = http
        .get_authorized(
            OFFLINE_LIST_URL,
            &[("page", query.page.to_string())],
            access_token,
        )
        .await?;
    parse_task_page(&response, query.page)
}

pub async fn get_offline_quota(
    http: &HttpClient,
    access_token: &str,
) -> Result<OfflineQuota, CoreError> {
    let response = http
        .get_authorized(OFFLINE_QUOTA_URL, &[], access_token)
        .await?;
    parse_quota(&response)
}

pub async fn add_offline_urls(
    http: &HttpClient,
    access_token: &str,
    request: &AddOfflineUrlsRequest,
) -> Result<AddOfflineUrlsResult, CoreError> {
    submit_url_batches(request, |urls, wp_path_id| async move {
        let urls_joined = urls.join("\n");
        http.post_form_authorized(
            OFFLINE_ADD_URLS_URL,
            &[
                ("urls", urls_joined.as_str()),
                ("wp_path_id", wp_path_id.as_str()),
            ],
            access_token,
        )
        .await
    })
    .await
}

async fn submit_url_batches<F, Fut>(
    request: &AddOfflineUrlsRequest,
    mut submit: F,
) -> Result<AddOfflineUrlsResult, CoreError>
where
    F: FnMut(Vec<String>, String) -> Fut,
    Fut: std::future::Future<Output = Result<Value, CoreError>>,
{
    // 全量校验先于首次写请求，避免后面的无效链接导致前面已创建的结果丢失。
    let urls = normalize_urls(&request.urls)?;
    let wp_path_id = normalize_wp_path_id(request.wp_path_id.as_deref())?;
    let mut result = AddOfflineUrlsResult {
        outcomes: Vec::with_capacity(urls.len()),
        error: None,
    };
    for batch in urls.chunks(ADD_URLS_BATCH_SIZE) {
        match submit(batch.to_vec(), wp_path_id.to_owned())
            .await
            .and_then(|response| parse_add_urls(&response, batch))
        {
            Ok(outcomes) => {
                let unconfirmed = outcomes
                    .iter()
                    .any(|item| item.status == AddOfflineUrlStatus::Unconfirmed);
                result.outcomes.extend(outcomes);
                if unconfirmed {
                    result.error = Some(CoreError::INVALID_RESPONSE);
                }
            }
            Err(error) => {
                result.error = Some(error);
                // 超时/断网也可能发生在服务端创建之后，不把当前批伪装成确定失败。
                result
                    .outcomes
                    .extend(batch.iter().map(|url| AddOfflineUrlOutcome {
                        url: url.clone(),
                        status: AddOfflineUrlStatus::Unconfirmed,
                        info_hash: None,
                    }));
            }
        }
        if result.error.is_some() {
            result
                .outcomes
                .extend(
                    urls[result.outcomes.len()..]
                        .iter()
                        .map(|url| AddOfflineUrlOutcome {
                            url: url.clone(),
                            status: AddOfflineUrlStatus::NotSubmitted,
                            info_hash: None,
                        }),
                );
            break;
        }
    }
    Ok(result)
}

pub async fn delete_offline_task(
    http: &HttpClient,
    access_token: &str,
    request: &DeleteOfflineTaskRequest,
) -> Result<(), CoreError> {
    let info_hash = normalize_info_hash(&request.info_hash)?;
    let del_source = if request.delete_source_file { "1" } else { "0" };
    let response = http
        .post_form_authorized(
            OFFLINE_DELETE_URL,
            &[
                ("info_hash", info_hash.as_str()),
                ("del_source_file", del_source),
            ],
            access_token,
        )
        .await?;
    let _ = unwrap_envelope(read_envelope(&response)?)?;
    Ok(())
}

pub async fn clear_offline_tasks(
    http: &HttpClient,
    access_token: &str,
    flag: OfflineClearFlag,
) -> Result<(), CoreError> {
    let response = http
        .post_form_authorized(OFFLINE_CLEAR_URL, &[("flag", flag.as_str())], access_token)
        .await?;
    let _ = unwrap_envelope(read_envelope(&response)?)?;
    Ok(())
}

/// 网盘内已有种子文件 → 解析并添加 BT 离线任务。
/// `pick_code` / SHA-1 经 `get_download_source` 取得，不向调用方回传。
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineBtRequest {
    /// 网盘中 `.torrent` 文件的 file_id。
    pub torrent_file_id: String,
    /// 保存目录 ID；空或省略时用根目录 `"0"`。
    pub wp_path_id: Option<String>,
    /// 可选：要下载的种子内文件下标（0-based）。空则全选。
    pub wanted: Option<Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineBtResult {
    pub info_hash: String,
    pub torrent_name: String,
    pub file_count: u32,
    pub file_size: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineTorrentLocalRequest {
    /// 本地 `.torrent` 绝对路径。
    pub local_path: String,
    pub wp_path_id: Option<String>,
    /// 可选：要下载的种子内文件下标（0-based）。空则按解析默认勾选。
    pub wanted: Option<Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOfflineTorrentLocalOutcome {
    pub path: String,
    pub ok: bool,
    pub result: Option<AddOfflineBtResult>,
    pub error: Option<CoreError>,
}

/// 种子内单个文件（展示用；不含 pick_code / SHA-1）。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileEntry {
    pub index: u32,
    pub path: String,
    pub size: u64,
    /// 开放接口默认是否勾选（`wanted != 0`）。
    pub selected: bool,
}

/// `/open/offline/torrent` 解析结果的安全投影，供勾选 UI 使用。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentPreview {
    pub info_hash: String,
    pub torrent_name: String,
    pub file_count: u32,
    pub file_size: u64,
    pub files: Vec<TorrentFileEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewOfflineBtRequest {
    pub torrent_file_id: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewOfflineTorrentLocalRequest {
    pub local_path: String,
    pub wp_path_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewOfflineTorrentLocalResult {
    pub session_id: String,
    pub path: String,
    pub preview: TorrentPreview,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmOfflineTorrentLocalRequest {
    pub session_id: String,
    pub wanted: Option<Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq)]
struct TorrentInfo {
    info_hash: String,
    torrent_name: String,
    file_count: u32,
    file_size: u64,
    /// 0-based 下标列表，来自解析结果或 file_count 推得（默认勾选）。
    file_indices: Vec<u32>,
    files: Vec<TorrentFileEntry>,
}

impl TorrentInfo {
    fn into_preview(self) -> TorrentPreview {
        TorrentPreview {
            info_hash: self.info_hash,
            torrent_name: self.torrent_name,
            file_count: self.file_count,
            file_size: self.file_size,
            files: self.files,
        }
    }
}

pub async fn add_offline_bt(
    http: &HttpClient,
    access_token: &str,
    request: &AddOfflineBtRequest,
) -> Result<AddOfflineBtResult, CoreError> {
    let file_id = normalize_torrent_file_id(&request.torrent_file_id)?;
    let wp_path_id = normalize_wp_path_id(request.wp_path_id.as_deref())?;
    let source = files::get_download_source(http, access_token, &file_id).await?;
    add_offline_bt_from_source(
        http,
        access_token,
        &source,
        wp_path_id,
        request.wanted.as_deref(),
    )
    .await
}

/// 仅解析种子文件列表，不添加任务；不向调用方回传 pick_code / SHA-1。
pub async fn preview_offline_bt(
    http: &HttpClient,
    access_token: &str,
    request: &PreviewOfflineBtRequest,
) -> Result<TorrentPreview, CoreError> {
    let file_id = normalize_torrent_file_id(&request.torrent_file_id)?;
    let source = files::get_download_source(http, access_token, &file_id).await?;
    let torrent_sha1 = sha1_hex_upper(&source.sha1);
    let info = parse_torrent(http, access_token, &torrent_sha1, &source.pick_code).await?;
    Ok(info.into_preview())
}

pub async fn preview_offline_bt_with_pick(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
    torrent_sha1: &str,
) -> Result<TorrentPreview, CoreError> {
    let info = parse_torrent(http, access_token, torrent_sha1, pick_code).await?;
    Ok(info.into_preview())
}

pub async fn add_offline_bt_from_source(
    http: &HttpClient,
    access_token: &str,
    source: &DownloadSource,
    wp_path_id: &str,
    wanted: Option<&[u32]>,
) -> Result<AddOfflineBtResult, CoreError> {
    let torrent_sha1 = sha1_hex_upper(&source.sha1);
    add_offline_bt_with_pick(
        http,
        access_token,
        &source.pick_code,
        &torrent_sha1,
        wp_path_id,
        wanted,
    )
    .await
}

pub async fn add_offline_bt_with_pick(
    http: &HttpClient,
    access_token: &str,
    pick_code: &str,
    torrent_sha1: &str,
    wp_path_id: &str,
    wanted: Option<&[u32]>,
) -> Result<AddOfflineBtResult, CoreError> {
    let info = parse_torrent(http, access_token, torrent_sha1, pick_code).await?;
    let wanted_str = build_wanted(wanted, &info)?;
    let save_path = info.torrent_name.as_str();
    let response = http
        .post_form_authorized(
            OFFLINE_ADD_BT_URL,
            &[
                ("info_hash", info.info_hash.as_str()),
                ("wanted", wanted_str.as_str()),
                ("save_path", save_path),
                ("torrent_sha1", torrent_sha1),
                ("pick_code", pick_code),
                ("wp_path_id", wp_path_id),
            ],
            access_token,
        )
        .await?;
    let _ = unwrap_envelope(read_envelope(&response)?)?;
    Ok(AddOfflineBtResult {
        info_hash: info.info_hash,
        torrent_name: info.torrent_name,
        file_count: info.file_count,
        file_size: info.file_size,
    })
}

async fn parse_torrent(
    http: &HttpClient,
    access_token: &str,
    torrent_sha1: &str,
    pick_code: &str,
) -> Result<TorrentInfo, CoreError> {
    if torrent_sha1.len() != 40 || !torrent_sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::INVALID_QUERY);
    }
    if pick_code.is_empty() || pick_code.len() > 128 || pick_code.contains('\0') {
        return Err(CoreError::INVALID_QUERY);
    }
    let response = http
        .post_form_authorized(
            OFFLINE_TORRENT_URL,
            &[("torrent_sha1", torrent_sha1), ("pick_code", pick_code)],
            access_token,
        )
        .await?;
    parse_torrent_info(&response)
}

fn parse_torrent_info(value: &Value) -> Result<TorrentInfo, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let info_hash =
        optional_info_hash(object.get("info_hash"))?.ok_or(CoreError::INVALID_RESPONSE)?;
    let torrent_name = match object.get("torrent_name") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };
    let file_count = json::u64(
        object
            .get("file_count")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )? as u32;
    let file_size = match object.get("file_size") {
        None | Some(Value::Null) => 0,
        Some(v) => json::u64(v)?,
    };
    let mut files = Vec::new();
    let mut file_indices = Vec::new();
    match object.get("torrent_filelist") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                let item_obj = json::object(item)?;
                let path = match item_obj.get("path") {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Null) | None => String::new(),
                    Some(_) => return Err(CoreError::INVALID_RESPONSE),
                };
                let size = match item_obj.get("size") {
                    None | Some(Value::Null) => 0,
                    Some(v) => json::u64(v)?,
                };
                // wanted==0 表示默认不选；其它（含缺省）视为可选中。
                let selected = match item_obj.get("wanted") {
                    None | Some(Value::Null) => true,
                    Some(v) => json::i64(v)? != 0,
                };
                let index = index as u32;
                if selected {
                    file_indices.push(index);
                }
                files.push(TorrentFileEntry {
                    index,
                    path,
                    size,
                    selected,
                });
            }
        }
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    }
    let resolved_count = if file_count == 0 {
        if files.is_empty() {
            return Err(CoreError::INVALID_RESPONSE);
        }
        files.len() as u32
    } else {
        file_count
    };
    if files.is_empty() {
        files = (0..resolved_count)
            .map(|index| TorrentFileEntry {
                index,
                path: format!("文件 {}", index + 1),
                size: 0,
                selected: true,
            })
            .collect();
        file_indices = (0..resolved_count).collect();
    } else if file_indices.is_empty() {
        // 列表存在但全部默认不选时，仍允许用户在 UI 勾选；默认勾选为空由前端/build_wanted 拦截。
        file_indices = Vec::new();
    }
    Ok(TorrentInfo {
        info_hash,
        torrent_name,
        file_count: resolved_count,
        file_size,
        file_indices,
        files,
    })
}

fn build_wanted(wanted: Option<&[u32]>, info: &TorrentInfo) -> Result<String, CoreError> {
    let indices: Vec<u32> = match wanted {
        None | Some([]) => info.file_indices.clone(),
        Some(list) => {
            let max = info.file_count.saturating_sub(1);
            for &idx in list {
                if idx > max {
                    return Err(CoreError::INVALID_QUERY);
                }
            }
            list.to_vec()
        }
    };
    if indices.is_empty() {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(indices
        .iter()
        .map(|idx| idx.to_string())
        .collect::<Vec<_>>()
        .join(","))
}

fn normalize_torrent_file_id(value: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !is_folder_id(trimmed) {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(trimmed.to_owned())
}

fn sha1_hex_upper(sha1: &[u8; 20]) -> String {
    let mut out = String::with_capacity(40);
    for byte in sha1 {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

fn normalize_urls(urls: &[String]) -> Result<Vec<String>, CoreError> {
    let mut cleaned = Vec::new();
    for raw in urls {
        let trimmed = clean_url(raw);
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() > 4096 || trimmed.contains(['\0', '\r', '\n']) {
            return Err(CoreError::INVALID_QUERY);
        }
        // 允许 http(s)/ftp/magnet/ed2k 等链接；不做协议白名单臆造，仅排除明显空白。
        cleaned.push(trimmed);
    }
    if cleaned.is_empty() {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(cleaned)
}

/// 对齐 115-Desktop 的添加前清理：去零宽字符、解码 HTML 实体
/// （`remove_zero_width_chars` + `html.unescape`，见 docs/archive/analysis/offline-tasks.md）。
/// 实体解码只覆盖 `&amp;` 等五个命名实体与数字实体，不复制完整实体表。
fn clean_url(raw: &str) -> String {
    let stripped: String = raw.trim().chars().filter(|c| !is_zero_width(*c)).collect();
    decode_html_entities(&stripped)
}

fn is_zero_width(c: char) -> bool {
    matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0xFEFF)
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        match parse_entity(tail) {
            Some((decoded, consumed)) => {
                out.push_str(&decoded);
                rest = &tail[consumed..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// 解析 `tail` 起始处的 HTML 实体，返回解码文本与含 `;` 的消耗长度。
fn parse_entity(tail: &str) -> Option<(String, usize)> {
    let semicolon = tail[1..].find(';')? + 1;
    let body = &tail[1..semicolon];
    if body.is_empty() || body.len() > 8 {
        return None;
    }
    let consumed = semicolon + 1;
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|c| (c.to_string(), consumed));
    }
    if let Some(dec) = body.strip_prefix('#') {
        let code = dec.parse::<u32>().ok()?;
        return char::from_u32(code).map(|c| (c.to_string(), consumed));
    }
    let decoded = match body {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => return None,
    };
    Some((decoded.to_owned(), consumed))
}

fn normalize_wp_path_id(value: Option<&str>) -> Result<&str, CoreError> {
    match value {
        None | Some("") => Ok("0"),
        Some(id) if is_folder_id(id) => Ok(id),
        Some(_) => Err(CoreError::INVALID_TARGET),
    }
}

fn is_folder_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn normalize_info_hash(value: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(CoreError::INVALID_QUERY);
    }
    if !trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CoreError::INVALID_QUERY);
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn parse_task_page(value: &Value, requested_page: u32) -> Result<OfflineTaskPage, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;

    let page = json::u64(object.get("page").ok_or(CoreError::INVALID_RESPONSE)?)? as u32;
    let page_count = json::u64(
        object
            .get("page_count")
            .ok_or(CoreError::INVALID_RESPONSE)?,
    )? as u32;
    let count = json::u64(object.get("count").ok_or(CoreError::INVALID_RESPONSE)?)?;
    if page != requested_page {
        return Err(CoreError::INVALID_RESPONSE);
    }

    let tasks = match object.get("tasks") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut tasks = Vec::with_capacity(items.len());
            for item in items {
                tasks.push(parse_task(item)?);
            }
            tasks
        }
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };

    let has_more = page_count > 0 && page < page_count;
    Ok(OfflineTaskPage {
        page,
        page_count,
        count,
        tasks,
        has_more,
    })
}

fn parse_task(value: &Value) -> Result<OfflineTask, CoreError> {
    let object = json::object(value)?;
    let info_hash =
        optional_info_hash(object.get("info_hash"))?.ok_or(CoreError::INVALID_RESPONSE)?;
    let name = match object.get("name") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(_) => return Err(CoreError::INVALID_RESPONSE),
    };
    let size = match object.get("size") {
        None | Some(Value::Null) => 0,
        Some(v) => json::u64(v)?,
    };
    let percent_done = parse_percent(object.get("percentDone"))?;
    let status = match object.get("status") {
        Some(v) => json::i64(v)? as i32,
        None => return Err(CoreError::INVALID_RESPONSE),
    };
    let url = json::optional_text(object.get("url"))?;
    let add_time = json::optional_i64(object.get("add_time"))?;
    let last_update = json::optional_i64(object.get("last_update"))?;
    let file_id = optional_folder_id(object.get("file_id"))?;
    let wp_path_id = optional_folder_id(object.get("wp_path_id"))?;
    let is_directory = match object.get("file_category") {
        None | Some(Value::Null) => None,
        Some(v) => match json::u64(v)? {
            0 => Some(true),
            1 => Some(false),
            _ => return Err(CoreError::INVALID_RESPONSE),
        },
    };

    Ok(OfflineTask {
        info_hash,
        name,
        size,
        percent_done,
        status,
        url,
        add_time,
        last_update,
        file_id,
        wp_path_id,
        is_directory,
    })
}

fn parse_percent(value: Option<&Value>) -> Result<f64, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(0.0),
        Some(Value::Number(number)) => number
            .as_f64()
            .ok_or(CoreError::INVALID_RESPONSE)
            .map(|n| n.clamp(0.0, 100.0)),
        Some(Value::String(text)) if !text.is_empty() => text
            .parse::<f64>()
            .map(|n| n.clamp(0.0, 100.0))
            .map_err(|_| CoreError::INVALID_RESPONSE),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn optional_info_hash(value: Option<&Value>) -> Result<Option<String>, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => {
            if text.len() > 128 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(CoreError::INVALID_RESPONSE);
            }
            Ok(Some(text.to_ascii_lowercase()))
        }
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

fn optional_folder_id(value: Option<&Value>) -> Result<Option<String>, CoreError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() || text == "0" => {
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(text.clone()))
            }
        }
        Some(v) => match json::id(v) {
            Ok(id) => Ok(Some(id)),
            Err(_) => {
                // 部分任务在未完成时 file_id 可能为空字符串以外的占位；拒绝非数字。
                match v {
                    Value::String(text) if text.is_empty() => Ok(None),
                    _ => Err(CoreError::INVALID_RESPONSE),
                }
            }
        },
    }
}

fn parse_quota(value: &Value) -> Result<OfflineQuota, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let object = json::object(&data)?;
    let count = json::u64(object.get("count").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let used = json::u64(object.get("used").ok_or(CoreError::INVALID_RESPONSE)?)?;
    let surplus = match object.get("surplus") {
        None | Some(Value::Null) => None,
        Some(v) => Some(json::u64(v)?),
    };
    Ok(OfflineQuota {
        count,
        used,
        surplus,
    })
}

fn parse_add_urls(
    value: &Value,
    submitted: &[String],
) -> Result<Vec<AddOfflineUrlOutcome>, CoreError> {
    let data = unwrap_envelope(read_envelope(value)?)?;
    let items = match data {
        Value::Array(items) => items,
        // 部分成功场景仍可能包在对象里；未核验到则拒绝臆造。
        _ => return Err(CoreError::INVALID_RESPONSE),
    };

    if items.len() != submitted.len() {
        return Err(CoreError::INVALID_RESPONSE);
    }
    let mut outcomes: Vec<Option<AddOfflineUrlOutcome>> = vec![None; submitted.len()];
    for (index, item) in items.into_iter().enumerate() {
        let object = json::object(&item)?;
        let url = json::optional_text(object.get("url"))?;
        let state = json::flag(object.get("state"))?;
        let info_hash = optional_info_hash(object.get("info_hash"))?;
        // 有 URL 时按原输入匹配，支持重排与重复链接；缺 URL 沿用位置回填。
        let index = if url.is_empty() {
            index
        } else {
            submitted
                .iter()
                .enumerate()
                .position(|(i, candidate)| candidate == &url && outcomes[i].is_none())
                .ok_or(CoreError::INVALID_RESPONSE)?
        };
        if outcomes[index].is_some() {
            return Err(CoreError::INVALID_RESPONSE);
        }
        let status = if !state {
            AddOfflineUrlStatus::Failed
        } else if info_hash.is_some() {
            AddOfflineUrlStatus::Added
        } else {
            AddOfflineUrlStatus::Unconfirmed
        };
        outcomes[index] = Some(AddOfflineUrlOutcome {
            url: submitted[index].clone(),
            status,
            info_hash,
        });
    }

    outcomes
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(CoreError::INVALID_RESPONSE)
}

/// 读取本地链接列表文本（.txt），上限 1 MiB，供云下载弹层解析。
pub async fn read_local_text_file(path: &str) -> Result<String, CoreError> {
    let path = path.trim();
    if path.is_empty() {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    if !meta.is_file() {
        return Err(CoreError::UPLOAD_PATH_INVALID);
    }
    const MAX_BYTES: u64 = 1024 * 1024;
    if meta.len() > MAX_BYTES {
        return Err(CoreError::INVALID_QUERY);
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|_| CoreError::UPLOAD_PATH_INVALID)?;
    String::from_utf8(bytes).map_err(|_| CoreError::INVALID_QUERY)
}

/// 将导出文本写入本地 `.csv` / `.txt` 文件（上限 10 MiB）。
pub async fn write_local_text_file(path: &str, content: &str) -> Result<(), CoreError> {
    let trimmed = path.trim();
    let target = std::path::Path::new(trimmed);
    if trimmed.is_empty() || trimmed.contains('\0') || !target.is_absolute() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    let extension = target
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    if extension != "csv" && extension != "txt" {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    if content.len() > 10 * 1024 * 1024 {
        return Err(CoreError::INVALID_QUERY);
    }
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or(CoreError::SAVE_PATH_INVALID)?;
    let parent_meta = tokio::fs::symlink_metadata(parent)
        .await
        .map_err(|_| CoreError::SAVE_PATH_INVALID)?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    if let Ok(meta) = tokio::fs::symlink_metadata(target).await
        && (meta.file_type().is_symlink() || meta.is_dir())
    {
        return Err(CoreError::SAVE_PATH_INVALID);
    }
    tokio::fs::write(target, content.as_bytes())
        .await
        .map_err(|_| CoreError::LOCAL_FILE)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_task_list_page() {
        let value = json!({
            "state": 1,
            "data": {
                "page": 1,
                "page_count": 2,
                "count": 3,
                "tasks": [
                    {
                        "info_hash": "ABCDEF1234567890ABCDEF1234567890ABCDEF12",
                        "name": "示例任务",
                        "size": 1024,
                        "percentDone": 42.5,
                        "status": 1,
                        "url": "magnet:?xt=urn:btih:abc",
                        "add_time": 1700000000,
                        "last_update": 1700000100,
                        "file_id": "",
                        "wp_path_id": "0"
                    },
                    {
                        "info_hash": "1111111111111111111111111111111111111111",
                        "name": "完成",
                        "size": "2048",
                        "percentDone": 100,
                        "status": 2,
                        "url": "https://example.invalid/a.zip",
                        "file_id": "12345678901234567890",
                        "wp_path_id": "99"
                    }
                ]
            }
        });
        let page = parse_task_page(&value, 1).unwrap();
        assert_eq!(page.page, 1);
        assert_eq!(page.page_count, 2);
        assert_eq!(page.count, 3);
        assert!(page.has_more);
        assert_eq!(page.tasks.len(), 2);
        assert_eq!(
            page.tasks[0].info_hash,
            "abcdef1234567890abcdef1234567890abcdef12"
        );
        assert!((page.tasks[0].percent_done - 42.5).abs() < f64::EPSILON);
        assert_eq!(
            page.tasks[1].file_id.as_deref(),
            Some("12345678901234567890")
        );
        assert_eq!(page.tasks[1].size, 2048);
    }

    #[test]
    fn parses_quota_with_optional_surplus() {
        let value = json!({
            "state": true,
            "data": {
                "count": 1000,
                "used": 12,
                "surplus": 988
            }
        });
        let quota = parse_quota(&value).unwrap();
        assert_eq!(quota.count, 1000);
        assert_eq!(quota.used, 12);
        assert_eq!(quota.surplus, Some(988));
    }

    #[test]
    fn parses_add_urls_itemized_results() {
        let value = json!({
            "state": 1,
            "data": [
                {
                    "state": true,
                    "code": 0,
                    "message": "",
                    "info_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "url": "https://example.invalid/a.bin"
                },
                {
                    "state": false,
                    "code": 10008,
                    "message": "ignored",
                    "info_hash": "",
                    "url": "https://example.invalid/bad"
                }
            ]
        });
        let submitted = vec![
            "https://example.invalid/a.bin".to_string(),
            "https://example.invalid/bad".to_string(),
        ];
        let result = parse_add_urls(&value, &submitted).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].status, AddOfflineUrlStatus::Added);
        assert_eq!(
            result[0].info_hash.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(result[1].status, AddOfflineUrlStatus::Failed);
        assert_eq!(result[1].info_hash, None);
    }

    #[test]
    fn rejects_empty_url_batch() {
        assert_eq!(normalize_urls(&[]).unwrap_err(), CoreError::INVALID_QUERY);
        assert_eq!(
            normalize_urls(&[String::new(), "  ".to_string()]).unwrap_err(),
            CoreError::INVALID_QUERY
        );
    }

    #[test]
    fn normalize_urls_accepts_inputs_larger_than_one_request() {
        let urls: Vec<String> = (0..205)
            .map(|i| format!("https://example.invalid/{i}"))
            .collect();
        assert_eq!(normalize_urls(&urls).unwrap(), urls);
    }

    fn url_request(count: usize) -> AddOfflineUrlsRequest {
        AddOfflineUrlsRequest {
            urls: (0..count)
                .map(|i| format!("https://example.invalid/{i}"))
                .collect(),
            wp_path_id: Some("42".to_owned()),
        }
    }

    fn added_urls_response(urls: &[String]) -> Value {
        json!({"state": true, "data": urls.iter().map(|url| json!({
            "state": true, "url": url,
            "info_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        })).collect::<Vec<_>>()})
    }

    #[tokio::test]
    async fn submits_one_hundred_and_multiple_batches_in_input_order() {
        for (count, expected_sizes) in [
            (1, vec![1]),
            (100, vec![100]),
            (101, vec![100, 1]),
            (200, vec![100, 100]),
            (205, vec![100, 100, 5]),
        ] {
            let request = url_request(count);
            let mut requests = Vec::new();
            let result = submit_url_batches(&request, |urls, folder| {
                assert_eq!(folder, "42");
                requests.push(urls.clone());
                std::future::ready(Ok(added_urls_response(&urls)))
            })
            .await
            .unwrap();
            assert_eq!(
                requests.iter().map(Vec::len).collect::<Vec<_>>(),
                expected_sizes
            );
            assert_eq!(
                requests.into_iter().flatten().collect::<Vec<_>>(),
                request.urls
            );
            assert_eq!(
                result
                    .outcomes
                    .iter()
                    .map(|o| o.url.clone())
                    .collect::<Vec<_>>(),
                request.urls
            );
            assert!(
                result
                    .outcomes
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::Added)
            );
            assert!(result.error.is_none());
        }
    }

    #[tokio::test]
    async fn batch_request_failure_retains_prior_success_and_stops_later_requests() {
        for error in [
            CoreError::NETWORK,
            CoreError::AUTH_EXPIRED,
            CoreError::RATE_LIMITED,
        ] {
            let mut calls = 0;
            let result = submit_url_batches(&url_request(205), |urls, _| {
                calls += 1;
                std::future::ready(if calls == 2 {
                    Err(error)
                } else {
                    Ok(added_urls_response(&urls))
                })
            })
            .await
            .unwrap();
            assert_eq!(calls, 2);
            assert_eq!(result.error, Some(error));
            assert_eq!(result.outcomes.len(), 205);
            assert!(
                result.outcomes[..100]
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::Added)
            );
            assert!(
                result.outcomes[100..200]
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::Unconfirmed)
            );
            assert!(
                result.outcomes[200..]
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::NotSubmitted)
            );
        }
    }

    #[tokio::test]
    async fn individual_rejections_do_not_prevent_the_remaining_batches() {
        let mut calls = 0;
        let result = submit_url_batches(&url_request(205), |urls, _| {
            calls += 1;
            let mut response = added_urls_response(&urls);
            if calls == 2 {
                response["data"][0]["state"] = json!(false);
                response["data"][0]["info_hash"] = json!("");
            }
            std::future::ready(Ok(response))
        })
        .await
        .unwrap();
        assert_eq!(calls, 3);
        assert!(result.error.is_none());
        assert_eq!(result.outcomes[100].status, AddOfflineUrlStatus::Failed);
        assert_eq!(
            result
                .outcomes
                .iter()
                .filter(|o| o.status == AddOfflineUrlStatus::Added)
                .count(),
            204
        );
    }

    #[tokio::test]
    async fn validates_all_links_and_folder_before_submitting_any_batch() {
        let mut invalid_link = url_request(205);
        invalid_link.urls[204] =
            "https://example.invalid/a&#10;https://example.invalid/b".to_owned();
        let mut invalid_folder = url_request(205);
        invalid_folder.wp_path_id = Some("not-a-folder-id".to_owned());
        for request in [invalid_link, invalid_folder, url_request(0)] {
            let mut calls = 0;
            assert!(
                submit_url_batches(&request, |_, _| {
                    calls += 1;
                    std::future::ready(Ok(json!(null)))
                })
                .await
                .is_err()
            );
            assert_eq!(calls, 0);
        }
    }

    #[tokio::test]
    async fn cleans_links_before_chunking_and_keeps_duplicate_inputs() {
        let mut request = url_request(101);
        request.urls[0] = "  https://example.invalid/0?x=1&amp;y=2\u{200B}  ".to_owned();
        request.urls[100] = request.urls[0].clone();
        request.urls.insert(1, "\u{200B}".to_owned());
        request.urls.insert(100, "  ".to_owned());
        let mut sizes = Vec::new();
        let result = submit_url_batches(&request, |urls, _| {
            sizes.push(urls.len());
            assert!(
                urls.iter()
                    .all(|url| !url.contains(['\r', '\n', '\u{200B}']))
            );
            std::future::ready(Ok(added_urls_response(&urls)))
        })
        .await
        .unwrap();
        assert_eq!(sizes, vec![100, 1]);
        assert_eq!(result.outcomes.len(), 101);
        assert_eq!(result.outcomes[0].url, "https://example.invalid/0?x=1&y=2");
        assert_eq!(result.outcomes[0].url, result.outcomes[100].url);
    }

    #[tokio::test]
    async fn ambiguous_batch_responses_stop_without_inventing_success_or_retrying() {
        for response in [
            json!({"state": true, "data": []}),
            json!({"state": true, "data": {"unexpected": true}}),
            json!({"state": false, "code": 10008}),
        ] {
            let mut calls = 0;
            let result = submit_url_batches(&url_request(205), |_, _| {
                calls += 1;
                std::future::ready(Ok(response.clone()))
            })
            .await
            .unwrap();
            assert_eq!(calls, 1);
            assert!(result.error.is_some());
            assert!(
                result.outcomes[..100]
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::Unconfirmed)
            );
            assert!(
                result.outcomes[100..]
                    .iter()
                    .all(|o| o.status == AddOfflineUrlStatus::NotSubmitted)
            );
        }
    }

    #[tokio::test]
    async fn missing_hash_keeps_known_results_but_stops_subsequent_batches() {
        let mut calls = 0;
        let result = submit_url_batches(&url_request(101), |urls, _| {
            calls += 1;
            let mut response = added_urls_response(&urls);
            response["data"][0]["info_hash"] = json!("");
            std::future::ready(Ok(response))
        })
        .await
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(result.error, Some(CoreError::INVALID_RESPONSE));
        assert_eq!(result.outcomes[0].status, AddOfflineUrlStatus::Unconfirmed);
        assert!(
            result.outcomes[1..100]
                .iter()
                .all(|o| o.status == AddOfflineUrlStatus::Added)
        );
        assert_eq!(
            result.outcomes[100].status,
            AddOfflineUrlStatus::NotSubmitted
        );
    }

    #[test]
    fn reconciles_response_urls_without_inventing_input_links() {
        let submitted = vec![
            "https://example.invalid/a".to_owned(),
            "https://example.invalid/b".to_owned(),
        ];
        let reversed = added_urls_response(&[submitted[1].clone(), submitted[0].clone()]);
        let outcomes = parse_add_urls(&reversed, &submitted).unwrap();
        assert_eq!(
            outcomes.iter().map(|o| o.url.clone()).collect::<Vec<_>>(),
            submitted
        );
        let mut missing_urls = added_urls_response(&submitted);
        missing_urls["data"][0]["url"] = json!("");
        missing_urls["data"][1]["url"] = json!("");
        assert_eq!(parse_add_urls(&missing_urls, &submitted).unwrap(), outcomes);
        let mut unexpected = reversed;
        unexpected["data"][0]["url"] = json!("https://example.invalid/not-submitted");
        assert_eq!(
            parse_add_urls(&unexpected, &submitted).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
        assert_eq!(
            serde_json::to_value(AddOfflineUrlStatus::NotSubmitted).unwrap(),
            json!("notSubmitted")
        );
    }

    #[test]
    fn clear_flag_serializes_expected_values() {
        assert_eq!(OfflineClearFlag::Done.as_str(), "0");
        assert_eq!(OfflineClearFlag::All.as_str(), "1");
        assert_eq!(OfflineClearFlag::Failed.as_str(), "2");
        assert_eq!(OfflineClearFlag::InProgress.as_str(), "3");
        assert_eq!(OfflineClearFlag::DoneWithFile.as_str(), "4");
        assert_eq!(OfflineClearFlag::AllWithFile.as_str(), "5");
    }

    #[test]
    fn normalize_urls_strips_zero_width_and_decodes_entities() {
        let result = normalize_urls(&[
            "https://example.invalid/a?x=1&amp;y=2".to_string(),
            "magnet:?xt=urn:btih:ab\u{200B}cd".to_string(),
            "https://example.invalid/&#x2F;path&#47;".to_string(),
        ])
        .unwrap();
        assert_eq!(
            result,
            vec![
                "https://example.invalid/a?x=1&y=2",
                "magnet:?xt=urn:btih:abcd",
                "https://example.invalid//path/",
            ]
        );
    }

    #[test]
    fn normalize_urls_keeps_plain_ampersand_and_unknown_entity() {
        let result =
            normalize_urls(&["https://example.invalid/?a=1&b=2&foo=bar;".to_string()]).unwrap();
        assert_eq!(result, vec!["https://example.invalid/?a=1&b=2&foo=bar;"]);
    }

    #[test]
    fn normalize_urls_rejects_zero_width_only_input() {
        assert_eq!(
            normalize_urls(&["\u{FEFF}\u{200B}".to_string()]).unwrap_err(),
            CoreError::INVALID_QUERY
        );
    }

    #[test]
    fn parses_torrent_info_and_defaults_wanted() {
        let value = json!({
            "state": 1,
            "data": {
                "file_size": 4096,
                "torrent_name": "示例种子",
                "file_count": 2,
                "info_hash": "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
                "torrent_filelist": [
                    {"size": 1024, "path": "a.bin", "wanted": 1},
                    {"size": 3072, "path": "b.bin", "wanted": 0}
                ]
            }
        });
        let info = parse_torrent_info(&value).unwrap();
        assert_eq!(info.info_hash, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert_eq!(info.torrent_name, "示例种子");
        assert_eq!(info.file_count, 2);
        assert_eq!(info.file_size, 4096);
        assert_eq!(info.file_indices, vec![0]);
        assert_eq!(info.files.len(), 2);
        assert_eq!(info.files[0].path, "a.bin");
        assert!(info.files[0].selected);
        assert_eq!(info.files[1].path, "b.bin");
        assert!(!info.files[1].selected);
        assert_eq!(build_wanted(None, &info).unwrap(), "0");
        assert_eq!(build_wanted(Some(&[0, 1]), &info).unwrap(), "0,1");
        assert_eq!(
            build_wanted(Some(&[2]), &info).unwrap_err(),
            CoreError::INVALID_QUERY
        );
    }

    #[test]
    fn parses_torrent_without_filelist_uses_file_count() {
        let value = json!({
            "state": true,
            "data": {
                "file_size": 10,
                "torrent_name": "single",
                "file_count": 3,
                "info_hash": "cccccccccccccccccccccccccccccccccccccccc",
                "torrent_filelist": null
            }
        });
        let info = parse_torrent_info(&value).unwrap();
        assert_eq!(info.file_indices, vec![0, 1, 2]);
        assert_eq!(info.files.len(), 3);
        assert_eq!(info.files[0].path, "文件 1");
        assert_eq!(build_wanted(None, &info).unwrap(), "0,1,2");
    }

    fn sample_offline_task(file_category: Option<i64>) -> Value {
        let mut value = json!({
            "info_hash": "abcdef1234567890abcdef1234567890abcdef12",
            "name": "n",
            "size": 1,
            "percentDone": 0,
            "status": 1
        });
        if let Some(category) = file_category {
            value["file_category"] = json!(category);
        }
        value
    }

    #[test]
    fn parses_task_file_category() {
        assert_eq!(
            parse_task(&sample_offline_task(Some(0)))
                .unwrap()
                .is_directory,
            Some(true)
        );
        assert_eq!(
            parse_task(&sample_offline_task(Some(1)))
                .unwrap()
                .is_directory,
            Some(false)
        );
        assert_eq!(
            parse_task(&sample_offline_task(None)).unwrap().is_directory,
            None
        );
        let mut absent = sample_offline_task(None);
        absent["file_category"] = json!(null);
        assert_eq!(parse_task(&absent).unwrap().is_directory, None);
        assert_eq!(
            parse_task(&sample_offline_task(Some(2))).unwrap_err(),
            CoreError::INVALID_RESPONSE
        );
    }

    #[tokio::test]
    async fn write_local_text_file_writes_csv_and_rejects_invalid_targets() {
        let dir = std::env::temp_dir().join(format!("yun115-export-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let csv = dir.join("out.csv");
        write_local_text_file(csv.to_str().unwrap(), "a,b\n1,2\n")
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(&csv).unwrap(), "a,b\n1,2\n");

        assert_eq!(
            write_local_text_file(dir.join("out.sh").to_str().unwrap(), "echo")
                .await
                .unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        assert_eq!(
            write_local_text_file(dir.join("out").to_str().unwrap(), "x")
                .await
                .unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        assert_eq!(
            write_local_text_file("relative.csv", "x")
                .await
                .unwrap_err(),
            CoreError::SAVE_PATH_INVALID
        );
        let huge = "x".repeat(10 * 1024 * 1024 + 1);
        assert_eq!(
            write_local_text_file(csv.to_str().unwrap(), &huge)
                .await
                .unwrap_err(),
            CoreError::INVALID_QUERY
        );
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

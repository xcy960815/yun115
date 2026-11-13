use std::fmt;

use serde::Serialize;
use serde::ser::Serializer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreError {
    pub code: &'static str,
    pub message: &'static str,
}

impl CoreError {
    pub const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    pub const AUTH_REQUIRED: Self = Self::new("AUTH_REQUIRED", "请先登录");
    pub const ACCOUNT_UNKNOWN: Self = Self::new("ACCOUNT_UNKNOWN", "保存的账号不存在");
    pub const AUTH_CANCELLED: Self = Self::new("AUTH_CANCELLED", "登录已取消");
    pub const AUTH_EXPIRED: Self = Self::new("AUTH_EXPIRED", "登录已失效，请重新扫码");
    pub const RATE_LIMITED: Self = Self::new("RATE_LIMITED", "请求过于频繁，请稍后重试");
    pub const NETWORK: Self = Self::new("NETWORK", "网络连接失败，请检查网络后重试");
    pub const UPSTREAM_REJECTED: Self = Self::new("UPSTREAM_REJECTED", "服务返回异常，请稍后重试");
    pub const INVALID_RESPONSE: Self = Self::new("INVALID_RESPONSE", "服务响应格式异常");
    pub const INVALID_QUERY: Self = Self::new("INVALID_QUERY", "查询参数无效");
    pub const INVALID_NAME: Self = Self::new("INVALID_NAME", "名称无效");
    pub const INVALID_TARGET: Self = Self::new("INVALID_TARGET", "目标位置无效");
    pub const INVALID_APP_ID: Self = Self::new("INVALID_APP_ID", "app_id 无效");
    pub const INVALID_DOWNLOAD_SETTINGS: Self =
        Self::new("INVALID_DOWNLOAD_SETTINGS", "下载设置无效");
    pub const BATCH_TOO_LARGE: Self = Self::new("BATCH_TOO_LARGE", "单次最多下载 500 个文件");
    pub const KEYCHAIN: Self = Self::new("KEYCHAIN", "系统钥匙串操作失败");
    pub const STORAGE: Self = Self::new("STORAGE", "本机设置读写失败");
    /// 下载相关错误；错误码面向前端，消息不包含任何接口 URL 或服务端原文。
    pub const TASK_UNKNOWN: Self = Self::new("TASK_UNKNOWN", "下载任务不存在");
    pub const TASK_CONFLICT: Self = Self::new("TASK_CONFLICT", "已有相同目标位置的下载任务");
    pub const TASK_STORAGE: Self = Self::new("TASK_STORAGE", "下载任务记录读写失败");
    pub const DOWNLOAD_BUSY: Self = Self::new("DOWNLOAD_BUSY", "下载仍在进行，不能重试");
    pub const SAVE_PATH_INVALID: Self = Self::new("SAVE_PATH_INVALID", "保存位置不可用");
    pub const TARGET_EXISTS: Self = Self::new("TARGET_EXISTS", "目标位置已有同名文件，请另选位置");
    pub const CANCELLED: Self = Self::new("CANCELLED", "下载已取消");
    pub const DOWNLOAD_INCOMPLETE: Self =
        Self::new("DOWNLOAD_INCOMPLETE", "下载未完成，数据不完整");
    pub const SHA1_MISMATCH: Self = Self::new("SHA1_MISMATCH", "下载内容与官方记录不一致");
    pub const LOCAL_FILE: Self = Self::new("LOCAL_FILE", "本机文件写入失败");
    pub const UPLOAD_TASK_UNKNOWN: Self = Self::new("UPLOAD_TASK_UNKNOWN", "上传任务不存在");
    pub const UPLOAD_BUSY: Self = Self::new("UPLOAD_BUSY", "上传仍在进行，不能重试");
    pub const UPLOAD_STATE_INVALID: Self = Self::new(
        "UPLOAD_STATE_INVALID",
        "当前上传状态不允许此操作，请刷新任务",
    );
    pub const UPLOAD_CANCELLED: Self = Self::new("UPLOAD_CANCELLED", "上传已取消");
    pub const UPLOAD_PATH_INVALID: Self = Self::new("UPLOAD_PATH_INVALID", "本地文件不可用");
    pub const UPLOAD_BATCH_TOO_LARGE: Self =
        Self::new("UPLOAD_BATCH_TOO_LARGE", "单次最多上传 100 个文件");
    pub const UPLOAD_TASK_CONFLICT: Self =
        Self::new("UPLOAD_TASK_CONFLICT", "同一文件已有进行中的上传任务");
    pub const UPLOAD_INTERRUPTED: Self =
        Self::new("UPLOAD_INTERRUPTED", "应用退出导致上传中断，可重试");
    /// 下载 URL query 缺少 s/us/uc 或无法解析为非负十进制整数。
    pub const SPEED_INFO_MISSING: Self =
        Self::new("SPEED_INFO_MISSING", "下载链接中未包含速度限制信息");
    /// get_info 未返回可用 pick_code，无法换取下载地址做速度分析。
    pub const PICK_CODE_MISSING: Self =
        Self::new("PICK_CODE_MISSING", "无法获取文件提取码，无法分析下载速度");
    /// downurl 失败或响应无法解析为可用 https 地址（分析路径专用文案）。
    pub const DOWNLOAD_URL_FAILED: Self = Self::new("DOWNLOAD_URL_FAILED", "获取下载链接失败");
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for CoreError {}

impl Serialize for CoreError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut structure = serializer.serialize_struct("CoreError", 2)?;
        structure.serialize_field("code", self.code)?;
        structure.serialize_field("message", self.message)?;
        structure.end()
    }
}

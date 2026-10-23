use std::time::{SystemTime, UNIX_EPOCH};

/// 统一时间源；登录过期与任务记录排序共用同一换算。
pub(crate) fn now_ms() -> i64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    i64::try_from(millis).unwrap_or(i64::MAX)
}

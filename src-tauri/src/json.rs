use serde_json::{Map, Value};

use crate::error::CoreError;

pub fn object(value: &Value) -> Result<&Map<String, Value>, CoreError> {
    value.as_object().ok_or(CoreError::INVALID_RESPONSE)
}

pub fn string(value: &Value) -> Result<&str, CoreError> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or(CoreError::INVALID_RESPONSE)
}

pub fn id(value: &Value) -> Result<String, CoreError> {
    match value {
        Value::String(text)
            if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Ok(text.clone())
        }
        Value::Number(number) => number
            .as_u64()
            .map(|number| number.to_string())
            .ok_or(CoreError::INVALID_RESPONSE),
        _ => Err(CoreError::INVALID_RESPONSE),
    }
}

pub fn u64(value: &Value) -> Result<u64, CoreError> {
    match value {
        Value::Number(number) => number.as_u64().ok_or(CoreError::INVALID_RESPONSE),
        Value::String(text) if !text.is_empty() => {
            text.parse::<u64>().map_err(|_| CoreError::INVALID_RESPONSE)
        }
        _ => Err(CoreError::INVALID_RESPONSE),
    }
}

pub fn i64(value: &Value) -> Result<i64, CoreError> {
    match value {
        Value::Number(number) => number.as_i64().ok_or(CoreError::INVALID_RESPONSE),
        Value::String(text) if !text.is_empty() => {
            text.parse::<i64>().map_err(|_| CoreError::INVALID_RESPONSE)
        }
        _ => Err(CoreError::INVALID_RESPONSE),
    }
}

pub fn optional_u64(value: Option<&Value>) -> Result<Option<u64>, CoreError> {
    value.map(u64).transpose()
}

pub fn optional_i64(value: Option<&Value>) -> Result<Option<i64>, CoreError> {
    value.map(i64).transpose()
}

pub fn flag(value: Option<&Value>) -> Result<bool, CoreError> {
    match value {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(Value::Number(number)) => match number.as_u64() {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(CoreError::INVALID_RESPONSE),
        },
        Some(Value::String(text)) => match text.as_str() {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(CoreError::INVALID_RESPONSE),
        },
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

pub fn optional_text(value: Option<&Value>) -> Result<String, CoreError> {
    match value {
        None => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(CoreError::INVALID_RESPONSE),
    }
}

pub fn req_str<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a str, CoreError> {
    string(map.get(key).ok_or(CoreError::INVALID_RESPONSE)?)
}

pub fn req_id(map: &Map<String, Value>, key: &str) -> Result<String, CoreError> {
    id(map.get(key).ok_or(CoreError::INVALID_RESPONSE)?)
}

pub fn req_u64(map: &Map<String, Value>, key: &str) -> Result<u64, CoreError> {
    u64(map.get(key).ok_or(CoreError::INVALID_RESPONSE)?)
}

pub fn req_i64(map: &Map<String, Value>, key: &str) -> Result<i64, CoreError> {
    i64(map.get(key).ok_or(CoreError::INVALID_RESPONSE)?)
}

pub fn opt_str(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn is_numeric_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn validate_https_url(raw: &str, err: CoreError) -> Result<String, CoreError> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| err)?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err(err);
    }
    Ok(url.into())
}

pub fn hex_upper(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

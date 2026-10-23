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

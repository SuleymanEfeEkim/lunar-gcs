//! JSON-RPC 2.0 message types and line-based codec for LunarUAV plugins (SPEC 4.1).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Standard JSON-RPC 2.0 and LunarUAV error codes.
pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

pub const PERMISSION_DENIED: i64 = -32001;
pub const PROTECTED_PARAM: i64 = -32002;
pub const NOT_CONNECTED: i64 = -32003;
pub const TIMEOUT: i64 = -32004;

/// RPC request or response identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Num(i64),
    Str(String),
}

impl std::fmt::Display for RpcId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Num(n) => write!(f, "{n}"),
            Self::Str(s) => write!(f, "{s}"),
        }
    }
}

impl From<i64> for RpcId {
    fn from(v: i64) -> Self {
        Self::Num(v)
    }
}

impl From<i32> for RpcId {
    fn from(v: i32) -> Self {
        Self::Num(v as i64)
    }
}

impl From<u64> for RpcId {
    fn from(v: u64) -> Self {
        Self::Num(v as i64)
    }
}

impl From<u32> for RpcId {
    fn from(v: u32) -> Self {
        Self::Num(v as i64)
    }
}

impl From<String> for RpcId {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<&str> for RpcId {
    fn from(v: &str) -> Self {
        Self::Str(v.to_string())
    }
}

fn default_jsonrpc() -> String {
    "2.0".to_string()
}

/// A JSON-RPC 2.0 request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    pub id: RpcId,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl Request {
    pub fn new(id: impl Into<RpcId>, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id: id.into(),
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC 2.0 notification (request without an id).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl Notification {
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(code: i64, message: impl Into<String>, data: Value) -> Self {
        Self {
            code,
            message: message.into(),
            data: Some(data),
        }
    }
}

/// Helper deserializer to treat an explicitly present JSON `null` as `Some(Value::Null)`
/// while an absent field defaults to `None`.
fn deserialize_some_value<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

/// A JSON-RPC 2.0 response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    pub id: RpcId,
    #[serde(
        default,
        deserialize_with = "deserialize_some_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    pub fn ok(id: impl Into<RpcId>, value: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id: id.into(),
            result: Some(value),
            error: None,
        }
    }

    pub fn err(id: impl Into<RpcId>, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id: id.into(),
            result: None,
            error: Some(RpcError::new(code, message)),
        }
    }

    pub fn err_with_data(
        id: impl Into<RpcId>,
        code: i64,
        message: impl Into<String>,
        data: Value,
    ) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id: id.into(),
            result: None,
            error: Some(RpcError::with_data(code, message, data)),
        }
    }
}

/// An incoming or outgoing JSON-RPC 2.0 message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Message {
    Request(Request),
    Notification(Notification),
    Response(Response),
}

impl Message {
    pub fn parse_line(line: &str) -> Result<Self, RpcParseError> {
        parse_line(line)
    }

    pub fn id(&self) -> Option<&RpcId> {
        match self {
            Self::Request(r) => Some(&r.id),
            Self::Response(r) => Some(&r.id),
            Self::Notification(_) => None,
        }
    }
}

/// Parse errors when reading line-delimited JSON-RPC messages.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RpcParseError {
    #[error("empty line")]
    Empty,
    #[error("json error: {0}")]
    Json(String),
    #[error("invalid message: {0}")]
    Invalid(String),
}

/// Parse a single line of text into a JSON-RPC 2.0 [`Message`].
pub fn parse_line(line: &str) -> Result<Message, RpcParseError> {
    if line.trim().is_empty() {
        return Err(RpcParseError::Empty);
    }

    let val: Value = serde_json::from_str(line).map_err(|e| RpcParseError::Json(e.to_string()))?;

    let obj = val
        .as_object()
        .ok_or_else(|| RpcParseError::Invalid("expected JSON object".to_string()))?;

    match obj.get("jsonrpc") {
        Some(Value::String(v)) if v == "2.0" => {}
        Some(Value::String(v)) => {
            return Err(RpcParseError::Invalid(format!(
                "invalid jsonrpc version: expected \"2.0\", got \"{v}\""
            )));
        }
        Some(_) => {
            return Err(RpcParseError::Invalid(
                "invalid jsonrpc field: expected string \"2.0\"".to_string(),
            ));
        }
        None => {
            return Err(RpcParseError::Invalid("missing jsonrpc field".to_string()));
        }
    }

    let has_method = obj.contains_key("method");
    let has_id = obj.contains_key("id");
    let has_result = obj.contains_key("result");
    let has_error = obj.contains_key("error");

    if has_method && has_id && !has_result && !has_error {
        let req: Request =
            serde_json::from_value(val).map_err(|e| RpcParseError::Invalid(e.to_string()))?;
        Ok(Message::Request(req))
    } else if has_method && !has_id && !has_result && !has_error {
        let notif: Notification =
            serde_json::from_value(val).map_err(|e| RpcParseError::Invalid(e.to_string()))?;
        Ok(Message::Notification(notif))
    } else if !has_method && has_id && (has_result ^ has_error) {
        let resp: Response =
            serde_json::from_value(val).map_err(|e| RpcParseError::Invalid(e.to_string()))?;
        Ok(Message::Response(resp))
    } else {
        Err(RpcParseError::Invalid(
            "message does not match Request, Notification, or Response pattern".to_string(),
        ))
    }
}

/// Encode a message into a single newline-terminated JSON string.
pub fn encode<T: Serialize>(msg: &T) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string(msg)?;
    s.push('\n');
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_round_trip_each_message_kind() {
        // Request with num id
        let req1 = Message::Request(Request::new(1, "test.method", json!({"key": "value"})));
        let enc1 = encode(&req1).expect("encode req1");
        let dec1 = parse_line(&enc1).expect("parse req1");
        assert_eq!(dec1, req1);

        // Request with str id
        let req2 = Message::Request(Request::new("req-99", "vehicle.command", json!([1, 2, 3])));
        let enc2 = encode(&req2).expect("encode req2");
        let dec2 = parse_line(&enc2).expect("parse req2");
        assert_eq!(dec2, req2);

        // Request with null/empty params
        let req3 = Message::Request(Request::new(42, "ping", Value::Null));
        let enc3 = encode(&req3).expect("encode req3");
        let dec3 = parse_line(&enc3).expect("parse req3");
        assert_eq!(dec3, req3);

        // Notification with params
        let notif1 =
            Message::Notification(Notification::new("bus.event", json!({"topic": "state"})));
        let enc_notif1 = encode(&notif1).expect("encode notif1");
        let dec_notif1 = parse_line(&enc_notif1).expect("parse notif1");
        assert_eq!(dec_notif1, notif1);

        // Notification with null params
        let notif2 = Message::Notification(Notification::new("shutdown", Value::Null));
        let enc_notif2 = encode(&notif2).expect("encode notif2");
        let dec_notif2 = parse_line(&enc_notif2).expect("parse notif2");
        assert_eq!(dec_notif2, notif2);

        // Response ok
        let resp_ok = Message::Response(Response::ok(10, json!({"status": "ready"})));
        let enc_ok = encode(&resp_ok).expect("encode resp_ok");
        let dec_ok = parse_line(&enc_ok).expect("parse resp_ok");
        assert_eq!(dec_ok, resp_ok);

        // Response ok with null result
        let resp_ok_null = Message::Response(Response::ok(11, Value::Null));
        let enc_ok_null = encode(&resp_ok_null).expect("encode resp_ok_null");
        let dec_ok_null = parse_line(&enc_ok_null).expect("parse resp_ok_null");
        assert_eq!(dec_ok_null, resp_ok_null);

        // Response err
        let resp_err = Message::Response(Response::err(12, PERMISSION_DENIED, "Permission denied"));
        let enc_err = encode(&resp_err).expect("encode resp_err");
        let dec_err = parse_line(&enc_err).expect("parse resp_err");
        assert_eq!(dec_err, resp_err);

        // Response err with data
        let resp_err_data = Message::Response(Response::err_with_data(
            "err-1",
            INVALID_PARAMS,
            "Invalid params",
            json!({"param": "alt", "expected": "number"}),
        ));
        let enc_err_data = encode(&resp_err_data).expect("encode resp_err_data");
        let dec_err_data = parse_line(&enc_err_data).expect("parse resp_err_data");
        assert_eq!(dec_err_data, resp_err_data);
    }

    #[test]
    fn test_parse_request_with_string_id() {
        let line = r#"{"jsonrpc":"2.0","id":"custom-id-123","method":"param.get","params":{"name":"FS_THR_ENABLE"}}"#;
        let msg = parse_line(line).expect("parse request with string id");
        match msg {
            Message::Request(req) => {
                assert_eq!(req.jsonrpc, "2.0");
                assert_eq!(req.id, RpcId::Str("custom-id-123".to_string()));
                assert_eq!(req.method, "param.get");
                assert_eq!(req.params, json!({"name": "FS_THR_ENABLE"}));
            }
            _ => panic!("expected Message::Request"),
        }
    }

    #[test]
    fn test_notification() {
        let line = r#"{"jsonrpc":"2.0","method":"ui.notify","params":{"level":"info","text":"Connected"}}"#;
        let msg = parse_line(line).expect("parse notification");
        match msg {
            Message::Notification(notif) => {
                assert_eq!(notif.jsonrpc, "2.0");
                assert_eq!(notif.method, "ui.notify");
                assert_eq!(notif.params, json!({"level": "info", "text": "Connected"}));
            }
            _ => panic!("expected Message::Notification"),
        }

        // Notification without params
        let line_no_params = r#"{"jsonrpc":"2.0","method":"heartbeat"}"#;
        let msg_no_params = parse_line(line_no_params).expect("parse notification without params");
        match msg_no_params {
            Message::Notification(notif) => {
                assert_eq!(notif.method, "heartbeat");
                assert_eq!(notif.params, Value::Null);
            }
            _ => panic!("expected Message::Notification"),
        }
    }

    #[test]
    fn test_response_with_error() {
        let line =
            r#"{"jsonrpc":"2.0","id":42,"error":{"code":-32601,"message":"Method not found"}}"#;
        let msg = parse_line(line).expect("parse response with error");
        match msg {
            Message::Response(resp) => {
                assert_eq!(resp.id, RpcId::Num(42));
                assert!(resp.result.is_none());
                let err = resp.error.expect("expected error object");
                assert_eq!(err.code, METHOD_NOT_FOUND);
                assert_eq!(err.message, "Method not found");
                assert!(err.data.is_none());
            }
            _ => panic!("expected Message::Response"),
        }
    }

    #[test]
    fn test_invalid_jsonrpc_version() {
        let line_v1 = r#"{"jsonrpc":"1.0","id":1,"method":"test"}"#;
        assert!(matches!(
            parse_line(line_v1),
            Err(RpcParseError::Invalid(_))
        ));

        let line_v3 = r#"{"jsonrpc":"3.0","id":1,"method":"test"}"#;
        assert!(matches!(
            parse_line(line_v3),
            Err(RpcParseError::Invalid(_))
        ));

        let line_missing = r#"{"id":1,"method":"test"}"#;
        assert!(matches!(
            parse_line(line_missing),
            Err(RpcParseError::Invalid(_))
        ));

        let line_num = r#"{"jsonrpc":2.0,"id":1,"method":"test"}"#;
        assert!(matches!(
            parse_line(line_num),
            Err(RpcParseError::Invalid(_))
        ));
    }

    #[test]
    fn test_missing_method_and_result() {
        let line_id_only = r#"{"jsonrpc":"2.0","id":1}"#;
        assert!(matches!(
            parse_line(line_id_only),
            Err(RpcParseError::Invalid(_))
        ));

        let line_empty_obj = r#"{"jsonrpc":"2.0"}"#;
        assert!(matches!(
            parse_line(line_empty_obj),
            Err(RpcParseError::Invalid(_))
        ));

        // Result and error both present
        let line_both =
            r#"{"jsonrpc":"2.0","id":1,"result":1,"error":{"code":-32600,"message":"bad"}}"#;
        assert!(matches!(
            parse_line(line_both),
            Err(RpcParseError::Invalid(_))
        ));

        // Method and result both present
        let line_method_result = r#"{"jsonrpc":"2.0","id":1,"method":"foo","result":1}"#;
        assert!(matches!(
            parse_line(line_method_result),
            Err(RpcParseError::Invalid(_))
        ));
    }

    #[test]
    fn test_empty_and_whitespace_lines() {
        assert_eq!(parse_line(""), Err(RpcParseError::Empty));
        assert_eq!(parse_line("   "), Err(RpcParseError::Empty));
        assert_eq!(parse_line("\t\r\n"), Err(RpcParseError::Empty));
    }

    #[test]
    fn test_invalid_json_syntax() {
        assert!(matches!(
            parse_line("{bad json"),
            Err(RpcParseError::Json(_))
        ));
        assert!(matches!(parse_line("123"), Err(RpcParseError::Invalid(_))));
    }

    #[test]
    fn test_encode_ends_with_exactly_one_newline() {
        let req = Request::new(
            1,
            "test.newline",
            json!({"multiline": "line1\nline2\r\nline3"}),
        );
        let encoded = encode(&req).expect("encode request with internal newlines");

        // The encoded string must end with '\n'
        assert!(encoded.ends_with('\n'));

        // serde_json escapes newlines inside strings as '\' and 'n', never emitting raw '\n'
        // So the output must contain exactly one raw '\n' character
        assert_eq!(encoded.matches('\n').count(), 1);
        assert!(!encoded[..encoded.len() - 1].contains('\n'));
        assert!(!encoded[..encoded.len() - 1].contains('\r'));
    }

    #[test]
    fn test_64kb_params_value_round_trips() {
        let big_str = "x".repeat(64 * 1024);
        let params = json!({
            "chunk_id": 1,
            "data": big_str,
            "size": 64 * 1024,
        });

        let req = Request::new("upload-chunk-1", "storage.set", params);
        let msg = Message::Request(req);

        let encoded = encode(&msg).expect("encode 64KB message");
        assert!(encoded.len() > 64 * 1024);
        assert_eq!(encoded.matches('\n').count(), 1);

        let parsed = parse_line(&encoded).expect("parse 64KB message");
        assert_eq!(parsed, msg);
    }
}

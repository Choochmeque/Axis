//! Messages on the agent WebSocket after the handshake.
//!
//! Text frames carry JSON; a successful `get_file_blob` reply is a binary frame:
//! the 8-byte big-endian call id followed by the file bytes.

use serde::{Deserialize, Serialize};
use serde_json::Value;

const ID_LEN: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    Call {
        id: u64,
        command: String,
        #[serde(default)]
        args: Value,
    },
    /// The app entered (`true`) or left (`false`) the foreground.
    Lifecycle { foreground: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AgentMessage {
    /// A command's result, or its error serialized as Tauri does.
    Reply {
        id: u64,
        result: Result<Value, Value>,
    },
    Event {
        name: String,
        payload: Value,
    },
    /// The agent cannot open a browser; the app does it.
    OpenUrl {
        url: String,
    },
}

pub fn blob_frame(id: u64, data: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(ID_LEN + data.len());
    frame.extend_from_slice(&id.to_be_bytes());
    frame.extend_from_slice(data);
    frame
}

pub fn parse_blob_frame(frame: &[u8]) -> Option<(u64, &[u8])> {
    let (id, data) = frame.split_first_chunk::<ID_LEN>()?;
    Some((u64::from_be_bytes(*id), data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn client_messages_use_the_documented_json() {
        let call: ClientMessage = serde_json::from_value(json!({
            "type": "call", "id": 7, "command": "get_branches", "args": { "filter": {} }
        }))
        .expect("call");
        assert_eq!(
            call,
            ClientMessage::Call {
                id: 7,
                command: "get_branches".into(),
                args: json!({ "filter": {} }),
            }
        );

        let no_args: ClientMessage =
            serde_json::from_value(json!({ "type": "call", "id": 1, "command": "get_settings" }))
                .expect("call without args");
        assert!(matches!(
            no_args,
            ClientMessage::Call {
                args: Value::Null,
                ..
            }
        ));

        let lifecycle: ClientMessage =
            serde_json::from_value(json!({ "type": "lifecycle", "foreground": false }))
                .expect("lifecycle");
        assert_eq!(lifecycle, ClientMessage::Lifecycle { foreground: false });
    }

    #[test]
    fn agent_messages_use_the_documented_json() {
        let cases = [
            (
                AgentMessage::Reply {
                    id: 7,
                    result: Ok(json!([1])),
                },
                json!({ "type": "reply", "id": 7, "result": { "Ok": [1] } }),
            ),
            (
                AgentMessage::Reply {
                    id: 8,
                    result: Err(json!({ "type": "NoRepositoryOpen" })),
                },
                json!({ "type": "reply", "id": 8, "result": { "Err": { "type": "NoRepositoryOpen" } } }),
            ),
            (
                AgentMessage::Event {
                    name: "head-changed-event".into(),
                    payload: json!({}),
                },
                json!({ "type": "event", "name": "head-changed-event", "payload": {} }),
            ),
            (
                AgentMessage::OpenUrl {
                    url: "https://example.com".into(),
                },
                json!({ "type": "openUrl", "url": "https://example.com" }),
            ),
        ];
        for (message, expected) in cases {
            assert_eq!(serde_json::to_value(&message).expect("serialize"), expected);
            assert_eq!(
                serde_json::from_value::<AgentMessage>(expected).expect("deserialize"),
                message
            );
        }
    }

    #[test]
    fn blob_frame_round_trips() {
        let frame = blob_frame(0x0102_0304_0506_0708, b"bytes");
        assert_eq!(&frame[..ID_LEN], &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            parse_blob_frame(&frame),
            Some((0x0102_0304_0506_0708, &b"bytes"[..]))
        );
        assert_eq!(parse_blob_frame(&blob_frame(3, b"")), Some((3, &b""[..])));
        assert_eq!(parse_blob_frame(&[0; ID_LEN - 1]), None);
    }
}

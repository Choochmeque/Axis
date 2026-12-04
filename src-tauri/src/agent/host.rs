use super::protocol::AgentMessage;
use crate::error::{AxisError, Result};
use crate::host::Host;
use serde_json::Value;
use tokio::sync::broadcast;

/// Events are small; progress bursts during a clone are the largest backlog.
const BACKLOG: usize = 1024;

/// Host for the agent: broadcasts events and URL requests to every connected app.
pub struct AgentHost {
    sender: broadcast::Sender<AgentMessage>,
}

impl AgentHost {
    pub fn new() -> Self {
        Self {
            sender: broadcast::channel(BACKLOG).0,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AgentMessage> {
        self.sender.subscribe()
    }
}

impl Default for AgentHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Host for AgentHost {
    fn emit_json(&self, event: &'static str, payload: Value) {
        let message = AgentMessage::Event {
            name: event.to_string(),
            payload,
        };
        // With no app connected nobody listens; the app reloads its state when it reconnects.
        if self.sender.send(message).is_err() {
            log::debug!("No app connected, dropped event {event}");
        }
    }

    fn open_url(&self, url: &str) -> Result<()> {
        let message = AgentMessage::OpenUrl {
            url: url.to_string(),
        };
        self.sender
            .send(message)
            .map(|_| ())
            .map_err(|_| AxisError::Other("Cannot open URL: no Axis app is connected".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::HeadChangedEvent;
    use crate::host;
    use serde_json::json;

    #[test]
    fn emitted_events_reach_subscribers() {
        let agent_host = AgentHost::new();
        let mut receiver = agent_host.subscribe();
        host::emit(&agent_host, &HeadChangedEvent {});
        assert_eq!(
            receiver.try_recv().expect("event"),
            AgentMessage::Event {
                name: "head-changed-event".into(),
                payload: Value::Null,
            }
        );
    }

    #[test]
    fn emit_without_subscribers_is_dropped() {
        AgentHost::default().emit_json("head-changed-event", json!({}));
    }

    #[test]
    fn open_url_needs_a_connected_app() {
        let agent_host = AgentHost::new();
        let err = agent_host
            .open_url("https://example.com")
            .expect_err("no app connected");
        assert!(matches!(err, AxisError::Other(_)));

        let mut receiver = agent_host.subscribe();
        agent_host
            .open_url("https://example.com")
            .expect("app connected");
        assert_eq!(
            receiver.try_recv().expect("open url"),
            AgentMessage::OpenUrl {
                url: "https://example.com".into(),
            }
        );
    }
}

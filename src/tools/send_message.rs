//! SendMessage tool - send messages to teammates
//!
//! Learning from Claude Code SendMessageTool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const TOOL_NAME: &str = "send_message";

#[derive(Debug)]
pub struct SendMessageTool;

#[derive(Debug, Deserialize)]
struct MessageInput {
    pub recipient: String,
    pub message: String,
    pub channel: Option<String>,
}

static MESSAGE_STORE: std::sync::LazyLock<std::sync::Mutex<Vec<MessageItem>>> = 
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MessageItem {
    pub id: String,
    pub recipient: String,
    pub message: String,
    pub channel: String,
    pub timestamp: String,
}

#[async_trait]
impl Tool for SendMessageTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Send a message to a teammate or channel"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "recipient": { "type": "string", "description": "Teammate ID or name" },
                "message": { "type": "string", "description": "Message content" },
                "channel": { "type": "string", "description": "Optional channel name" }
            },
            "required": ["recipient", "message"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: MessageInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let msg = MessageItem {
            id: uuid::Uuid::new_v4().to_string(),
            recipient: inp.recipient,
            message: inp.message,
            channel: inp.channel.unwrap_or_else(|| "default".to_string()),
            timestamp: chrono::Utc::now().to_rfc3339(),
        };

        let mut store = MESSAGE_STORE.lock().unwrap();
        store.push(msg.clone());

        ToolResult::Success(json!({ 
            "status": "sent", 
            "id": msg.id,
            "recipient": msg.recipient 
        }))
    }
}

//! TodoWrite tool - manage task list
//!
//! Learning from Claude Code TodoWriteTool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

pub const TOOL_NAME: &str = "todo_write";

static TODO_STORE: std::sync::LazyLock<Mutex<HashMap<String, TodoItem>>> = 
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub content: String,
    pub status: String,
    pub priority: String,
}

#[derive(Debug)]
pub struct TodoWriteTool;

#[derive(Debug, Deserialize)]
struct TodoInput {
    pub action: String,
    pub content: Option<String>,
    pub todo_id: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
}

#[async_trait]
impl Tool for TodoWriteTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Write, update, or list todos"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "update", "list", "delete", "complete"] },
                "content": { "type": "string" },
                "todo_id": { "type": "string" },
                "status": { "type": "string", "enum": ["pending", "completed", "cancelled"] },
                "priority": { "type": "string", "enum": ["high", "medium", "low"] }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TodoInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let mut store = TODO_STORE.lock().unwrap();

        match inp.action.as_str() {
            "add" => {
                let id = uuid::Uuid::new_v4().to_string();
                let item = TodoItem {
                    id: id.clone(),
                    content: inp.content.unwrap_or_default(),
                    status: inp.status.unwrap_or_else(|| "pending".to_string()),
                    priority: inp.priority.unwrap_or_else(|| "medium".to_string()),
                };
                store.insert(id.clone(), item);
                ToolResult::Success(json!({ "todo_id": id, "status": "added" }))
            }
            "update" => {
                if let Some(id) = inp.todo_id {
                    if let Some(item) = store.get_mut(&id) {
                        if let Some(c) = inp.content { item.content = c; }
                        if let Some(s) = inp.status { item.status = s; }
                        if let Some(p) = inp.priority { item.priority = p; }
                        ToolResult::Success(json!({ "todo_id": id, "status": "updated" }))
                    } else {
                        ToolResult::Error("Todo not found".to_string())
                    }
                } else {
                    ToolResult::Error("todo_id required".to_string())
                }
            }
            "complete" => {
                if let Some(id) = inp.todo_id {
                    if let Some(item) = store.get_mut(&id) {
                        item.status = "completed".to_string();
                        ToolResult::Success(json!({ "todo_id": id, "status": "completed" }))
                    } else {
                        ToolResult::Error("Todo not found".to_string())
                    }
                } else {
                    ToolResult::Error("todo_id required".to_string())
                }
            }
            "delete" => {
                if let Some(id) = inp.todo_id {
                    if store.remove(&id).is_some() {
                        ToolResult::Success(json!({ "todo_id": id, "status": "deleted" }))
                    } else {
                        ToolResult::Error("Todo not found".to_string())
                    }
                } else {
                    ToolResult::Error("todo_id required".to_string())
                }
            }
            "list" | _ => {
                let todos: Vec<_> = store.values().cloned().collect();
                ToolResult::Success(json!({ "todos": todos }))
            }
        }
    }
}

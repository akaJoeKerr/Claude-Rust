//! Task management tool - create, get, list, update tasks and handle outputs

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

pub const TOOL_NAME: &str = "task";

static TASK_STORE: std::sync::LazyLock<Mutex<HashMap<String, TaskItem>>> = 
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub agent_id: Option<String>,
}

#[derive(Debug)]
pub struct TaskTool;

#[derive(Debug, Deserialize)]
struct TaskInput {
    pub action: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub task_id: Option<String>,
    pub status: Option<String>,
    pub agent_id: Option<String>,
}

#[async_trait]
impl Tool for TaskTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Task management: create, get, list, update tasks"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["create", "get", "list", "update"] },
                "title": { "type": "string" },
                "description": { "type": "string" },
                "task_id": { "type": "string" },
                "status": { "type": "string", "enum": ["pending", "in_progress", "completed", "failed"] },
                "agent_id": { "type": "string" }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TaskInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let mut store = TASK_STORE.lock().unwrap();

        match inp.action.as_str() {
            "create" => {
                let id = uuid::Uuid::new_v4().to_string();
                let item = TaskItem {
                    id: id.clone(),
                    title: inp.title.unwrap_or_default(),
                    description: inp.description.unwrap_or_default(),
                    status: "pending".to_string(),
                    agent_id: inp.agent_id,
                };
                store.insert(id.clone(), item);
                ToolResult::Success(json!({ "task_id": id, "status": "created" }))
            }
            "get" => {
                let id = match inp.task_id {
                    Some(i) => i,
                    None => return ToolResult::Error("task_id required".to_string()),
                };
                if let Some(item) = store.get(&id) {
                    ToolResult::Success(json!({ "task": item }))
                } else {
                    ToolResult::Error("Task not found".to_string())
                }
            }
            "update" => {
                let id = match inp.task_id {
                    Some(i) => i,
                    None => return ToolResult::Error("task_id required".to_string()),
                };
                if let Some(item) = store.get_mut(&id) {
                    if let Some(t) = inp.title { item.title = t; }
                    if let Some(d) = inp.description { item.description = d; }
                    if let Some(s) = inp.status { item.status = s; }
                    if let Some(a) = inp.agent_id { item.agent_id = Some(a); }
                    ToolResult::Success(json!({ "task_id": id, "status": "updated" }))
                } else {
                    ToolResult::Error("Task not found".to_string())
                }
            }
            "list" | _ => {
                let tasks: Vec<_> = store.values().cloned().collect();
                ToolResult::Success(json!({ "tasks": tasks }))
            }
        }
    }
}

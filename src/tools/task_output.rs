//! TaskOutput tool - output task management

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

pub const TOOL_NAME: &str = "task_output";

static TASK_OUTPUTS: std::sync::LazyLock<Mutex<HashMap<String, TaskOutput>>> = 
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TaskOutput {
    pub task_id: String,
    pub status: String,
    pub result: Option<serde_json::Value>,
    pub outputs: Vec<serde_json::Value>,
}

#[derive(Debug)]
pub struct TaskOutputTool;

#[derive(Debug, Deserialize)]
struct TaskOutputInput {
    pub action: String,
    pub task_id: Option<String>,
    pub output: Option<serde_json::Value>,
}

#[async_trait]
impl Tool for TaskOutputTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Manage task outputs - get, add, or complete task outputs"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["get", "add", "complete"] },
                "task_id": { "type": "string" },
                "output": { "description": "Output data to add" }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TaskOutputInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let mut outputs = TASK_OUTPUTS.lock().unwrap();

        match inp.action.as_str() {
            "get" => {
                if let Some(id) = inp.task_id {
                    if let Some(out) = outputs.get(&id) {
                        ToolResult::Success(json!({ "task_id": id, "output": out }))
                    } else {
                        ToolResult::Error("Task not found".to_string())
                    }
                } else {
                    let all: Vec<_> = outputs.values().cloned().collect();
                    ToolResult::Success(json!({ "outputs": all }))
                }
            }
            "add" => {
                let id = match inp.task_id { Some(i) => i, None => return ToolResult::Error("task_id required".to_string()) };
                let output = inp.output.unwrap_or(json!(null));

                outputs.entry(id.clone()).or_insert_with(|| TaskOutput {
                    task_id: id.clone(),
                    status: "in_progress".to_string(),
                    result: None,
                    outputs: vec![],
                }).outputs.push(output);

                ToolResult::Success(json!({ "task_id": id, "status": "output_added" }))
            }
            "complete" => {
                let id = match inp.task_id { Some(i) => i, None => return ToolResult::Error("task_id required".to_string()) };
                if let Some(out) = outputs.get_mut(&id) {
                    out.status = "completed".to_string();
                    out.result = inp.output;
                    ToolResult::Success(json!({ "task_id": id, "status": "completed" }))
                } else {
                    ToolResult::Error("Task not found".to_string())
                }
            }
            _ => ToolResult::Error("Unknown action".to_string()),
        }
    }
}

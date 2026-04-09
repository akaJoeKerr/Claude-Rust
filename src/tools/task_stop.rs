//! TaskStop tool - stop running tasks

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

pub const TOOL_NAME: &str = "task_stop";

static RUNNING_TASKS: std::sync::LazyLock<Mutex<HashMap<String, RunningTask>>> = 
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunningTask {
    pub task_id: String,
    pub pid: Option<u32>,
    pub status: String,
}

#[derive(Debug)]
pub struct TaskStopTool;

#[derive(Debug, Deserialize)]
struct TaskStopInput {
    pub task_id: Option<String>,
    pub kill: Option<bool>,
}

#[async_trait]
impl Tool for TaskStopTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Stop a currently running task"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "task_id": { "type": "string", "description": "Task to stop" },
                "kill": { "type": "boolean", "description": "Force kill if needed" }
            },
            "required": ["task_id"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TaskStopInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let task_id = match inp.task_id { Some(i) => i, None => return ToolResult::Error("task_id required".to_string()) };

        let mut tasks = RUNNING_TASKS.lock().unwrap();

        if let Some(task) = tasks.get_mut(&task_id) {
            task.status = "stopped".to_string();

            if inp.kill.unwrap_or(false) {
                if let Some(pid) = task.pid {
                    #[cfg(unix)]
                    {
                        use std::process::Command;
                        let _ = Command::new("kill")
                            .arg("-9")
                            .arg(pid.to_string())
                            .status();
                    }
                }
            }

            ToolResult::Success(json!({ 
                "task_id": task_id,
                "status": "stopped"
            }))
        } else {
            ToolResult::Error("Task not found".to_string())
        }
    }
}

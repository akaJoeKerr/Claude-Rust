//! Cron/Schedule tool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH, Duration};
use std::collections::HashMap;

pub const CRON_CREATE_NAME: &str = "cron_create";
pub const CRON_LIST_NAME: &str = "cron_list";
pub const CRON_DELETE_NAME: &str = "cron_delete";

static CRON_JOBS: std::sync::LazyLock<Mutex<Vec<CronJob>>> = 
    std::sync::LazyLock::new(|| Mutex::new(Vec::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CronJob {
    pub id: String,
    pub name: String,
    pub schedule: String,
    pub target_id: String,
    pub last_run: Option<u64>,
    pub next_run: Option<u64>,
}

#[derive(Debug)]
pub struct CronTool {
    action: String,
}

#[derive(Debug, Deserialize)]
struct CronInput {
    pub schedule: Option<String>,
    pub target_id: Option<String>,
    pub cron_id: Option<String>,
}

impl CronTool {
    pub fn action(action: &str) -> Self {
        Self { action: action.to_string() }
    }
    
    fn calculate_next_run(schedule: &str) -> u64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_secs();

        if schedule == "@daily" { now + 86400 }
        else if schedule == "@hourly" { now + 3600 }
        else { now + 60 }
    }
}

#[async_trait]
impl Tool for CronTool {
    fn name(&self) -> &'static str {
        match self.action.as_str() {
            "create" => CRON_CREATE_NAME,
            "list" => CRON_LIST_NAME,
            "delete" => CRON_DELETE_NAME,
            _ => "cron"
        }
    }

    fn description(&self) -> &'static str {
        match self.action.as_str() {
            "create" => "Create a scheduled cron job",
            "list" => "List all cron jobs",
            "delete" => "Delete a cron job",
            _ => "Manage cron jobs"
        }
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        match self.action.as_str() {
            "create" => json!({
                "type": "object",
                "properties": {
                    "schedule": { "type": "string", "description": "Cron expression" },
                    "target_id": { "type": "string", "description": "Task ID to run" }
                },
                "required": ["schedule", "target_id"]
            }),
            "list" => json!({ "type": "object", "properties": {} }),
            "delete" => json!({
                "type": "object",
                "properties": { "cron_id": { "type": "string" } },
                "required": ["cron_id"]
            }),
            _ => json!({ "type": "object", "properties": {} })
        }
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: CronInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        match self.action.as_str() {
            "create" => {
                let schedule = match &inp.schedule { Some(ref s) => s, None => return ToolResult::Error("schedule required".to_string()) };
                let target = match &inp.target_id { Some(ref t) => t, None => return ToolResult::Error("target_id required".to_string()) };

                let id = uuid::Uuid::new_v4().to_string();
                let next_run = CronTool::calculate_next_run(schedule);

                let mut jobs = CRON_JOBS.lock().unwrap();
                let job_count = jobs.len();
                jobs.push(CronJob {
                    id: id.clone(),
                    name: format!("Cron {}", job_count),
                    schedule: schedule.clone(),
                    target_id: target.clone(),
                    last_run: None,
                    next_run: Some(next_run),
                });

                ToolResult::Success(json!({
                    "cron_id": id,
                    "schedule": inp.schedule.as_ref().unwrap_or(&"?".to_string()),
                    "target_id": inp.target_id.as_ref().unwrap_or(&"?".to_string()),
                    "next_run": next_run
                }))
            }
            "list" => {
                let jobs = CRON_JOBS.lock().unwrap();
                let all: Vec<_> = jobs.iter().cloned().collect();
                ToolResult::Success(json!({ "cron_jobs": all }))
            }
            "delete" => {
                let cron_id = match &inp.cron_id {
                    Some(ref id) => id.clone(),
                    None => return ToolResult::Error("cron_id required".to_string()),
                };
                let mut jobs = CRON_JOBS.lock().unwrap();
                let pos = jobs.iter().position(|j| j.id == cron_id);

                if let Some(idx) = pos {
                    jobs.remove(idx);
                    ToolResult::Success(json!({ "cron_id": cron_id, "status": "deleted" }))
                } else {
                    ToolResult::Error("Cron job not found".to_string())
                }
            }
            _ => ToolResult::Error("Invalid action".to_string()),
        }
    }
}

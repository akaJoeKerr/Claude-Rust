//! Team creation and deletion tools

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;

pub const TEAM_CREATE_NAME: &str = "team_create";
pub const TEAM_DELETE_NAME: &str = "team_delete";

static TEAMS: std::sync::LazyLock<Mutex<HashMap<String, Team>>> = 
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Team {
    pub id: String,
    pub name: String,
    pub description: String,
    pub members: Vec<String>,
    pub created_at: String,
}

#[derive(Debug)]
pub struct TeamCreateTool;

#[derive(Debug)]
pub struct TeamDeleteTool;

#[derive(Debug, Deserialize)]
struct TeamCreateInput {
    pub name: String,
    pub description: String,
    pub members: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct TeamDeleteInput {
    pub team_id: String,
}

#[async_trait]
impl Tool for TeamCreateTool {
    fn name(&self) -> &'static str { TEAM_CREATE_NAME }

    fn description(&self) -> &'static str {
        "Create a new team with members"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" },
                "description": { "type": "string" },
                "members": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["name"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TeamCreateInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let id = uuid::Uuid::new_v4().to_string();
        let team = Team {
            id: id.clone(),
            name: inp.name.clone(),
            description: inp.description,
            members: inp.members,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        let mut teams = TEAMS.lock().unwrap();
        teams.insert(id.clone(), team.clone());

        ToolResult::Success(json!({
            "team_id": id,
            "name": inp.name,
            "members": team.members.len()
        }))
    }
}

#[async_trait]
impl Tool for TeamDeleteTool {
    fn name(&self) -> &'static str { TEAM_DELETE_NAME }

    fn description(&self) -> &'static str {
        "Delete a team"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "team_id": { "type": "string" }
            },
            "required": ["team_id"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: TeamDeleteInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let mut teams = TEAMS.lock().unwrap();

        if teams.remove(&inp.team_id).is_some() {
            ToolResult::Success(json!({
                "team_id": inp.team_id,
                "status": "deleted"
            }))
        } else {
            ToolResult::Error("Team not found".to_string())
        }
    }
}

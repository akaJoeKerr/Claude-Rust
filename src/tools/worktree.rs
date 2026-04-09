//! Worktree tool - manage git worktrees
//!
//! Learning from Claude Code EnterWorktreeTool / ExitWorktreeTool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::process::Command;

pub const ENTER_WORKTREE_NAME: &str = "enter_worktree";
pub const EXIT_WORKTREE_NAME: &str = "exit_worktree";

#[derive(Debug)]
pub struct WorktreeTool;

#[derive(Debug, Deserialize)]
struct WorktreeInput {
    pub action: String,
    pub path: Option<String>,
    pub branch: Option<String>,
    pub create_path: Option<bool>,
}

#[async_trait]
impl Tool for WorktreeTool {
    fn name(&self) -> &'static str { "worktree" }

    fn description(&self) -> &'static str {
        "Manage git worktrees - create, enter, or remove worktrees"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["create", "list", "remove"] },
                "path": { "type": "string", "description": "Worktree path" },
                "branch": { "type": "string", "description": "Branch name" },
                "create_path": { "type": "boolean", "description": "Create directory if needed" }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: WorktreeInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        match inp.action.as_str() {
            "create" => {
                let path = match inp.path {
                    Some(p) => p,
                    None => return ToolResult::Error("path required".to_string()),
                };
                let branch = inp.branch.unwrap_or_else(|| "main".to_string());

                let output = Command::new("git")
                    .args(["worktree", "add", &path, &branch])
                    .output();

                match output {
                    Ok(o) if o.status.success() => {
                        ToolResult::Success(json!({ "status": "created", "path": path, "branch": branch }))
                    }
                    Ok(o) => {
                        ToolResult::Error(format!("Failed: {}", String::from_utf8_lossy(&o.stderr)))
                    }
                    Err(e) => ToolResult::Error(format!("Command error: {}", e)),
                }
            }
            "list" => {
                let output = Command::new("git")
                    .args(["worktree", "list"])
                    .output();

                match output {
                    Ok(o) if o.status.success() => {
                        let stdout = String::from_utf8_lossy(&o.stdout);
                        let worktrees: Vec<_> = stdout.lines()
                            .filter(|l| !l.is_empty())
                            .map(|l| l.to_string())
                            .collect();
                        ToolResult::Success(json!({ "worktrees": worktrees }))
                    }
                    Ok(o) => ToolResult::Error(format!("Failed: {}", String::from_utf8_lossy(&o.stderr))),
                    Err(e) => ToolResult::Error(format!("Command error: {}", e)),
                }
            }
            "remove" | _ => {
                let path = match inp.path {
                    Some(p) => p,
                    None => return ToolResult::Error("path required".to_string()),
                };

                let output = Command::new("git")
                    .args(["worktree", "remove", &path])
                    .output();

                match output {
                    Ok(o) if o.status.success() => {
                        ToolResult::Success(json!({ "status": "removed", "path": path }))
                    }
                    Ok(o) => ToolResult::Error(format!("Failed: {}", String::from_utf8_lossy(&o.stderr))),
                    Err(e) => ToolResult::Error(format!("Command error: {}", e)),
                }
            }
        }
    }
}

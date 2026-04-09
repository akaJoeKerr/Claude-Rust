//! Bash execution tool

use crate::permissions::{PermissionChecker, GitSafetyChecker, ReversibilityResult};
use crate::types::permission::BashCommandAnalysis;
use crate::types::{Tool, ToolContext, ToolInput, ToolOutput, ToolResult};
use crate::types::PermissionMode;
use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::process::Command;

/// Bash tool for executing shell commands
pub struct BashTool {
    shell: String,
    timeout_secs: u64,
    git_safety: Option<GitSafetyChecker>,
}

impl BashTool {
    pub fn new() -> Self {
        Self {
            shell: if cfg!(windows) {
                "cmd.exe".to_string()
            } else {
                "sh".to_string()
            },
            timeout_secs: 30,
            git_safety: None,
        }
    }

    pub fn with_git_safety(mut self, checker: GitSafetyChecker) -> Self {
        self.git_safety = Some(checker);
        self
    }

    pub fn with_shell(mut self, shell: impl Into<String>) -> Self {
        self.shell = shell.into();
        self
    }

    pub fn with_timeout(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Analyze command safety with git reversibility
    fn check_command_safety(&self, command: &str, cwd: &PathBuf) -> Option<ReversibilityResult> {
        if let Some(checker) = &self.git_safety {
            Some(checker.check_reversible(command))
        } else {
            None
        }
    }

    /// Execute a bash command as a string
    pub async fn execute_string(&self, command: &str) -> Result<BashOutput> {
        let start_time = std::time::Instant::now();

        tokio::select! {
            result = self.execute_command(command) => {
                let duration_ms = start_time.elapsed().as_millis();
                result.map(|(stdout, stderr, exit_code)| BashOutput {
                    stdout,
                    stderr,
                    exit_code,
                    duration_ms,
                    reversibility: None, // Will be set in execute()
                })
            }
            _ = tokio::time::sleep(tokio::time::Duration::from_secs(self.timeout_secs)) => {
                Ok(BashOutput {
                    stdout: String::new(),
                    stderr: format!("Command timed out after {} seconds", self.timeout_secs),
                    exit_code: -1,
                    duration_ms: (self.timeout_secs * 1000) as u128,
                    reversibility: None,
                })
            }
        }
    }

    async fn execute_command(&self, command: &str) -> Result<(String, String, i32)> {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", command]);
            c
        } else {
            let mut c = Command::new(&self.shell);
            c.arg("-c");
            c.arg(command);
            c
        };

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let output = cmd.output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok((stdout, stderr, exit_code))
    }
}

impl Default for BashTool {
    fn default() -> Self {
        Self::new()
    }
}

/// Output from bash command execution
#[derive(Debug, Clone, serde::Serialize)]
pub struct BashOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reversibility: Option<ReversibilityResult>,
}

#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &'static str {
        "bash"
    }

    fn description(&self) -> &'static str {
        "Execute a Bash command in the terminal. Use this for running tests, building projects, or any shell operations."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The command to execute"
                }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let command = input
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'command' field".to_string());

        match command {
            Ok(cmd) => {
                // Check git safety if enabled
                let reversibility = self.check_command_safety(cmd, &ctx.cwd);
                
                match self.execute_string(cmd).await {
                    Ok(mut output) => {
                        // Add reversibility info to output
                        if let Some(rev) = reversibility {
                            output.reversibility = Some(rev);
                        }
                        ToolResult::Success(json!(output))
                    },
                    Err(e) => ToolResult::Error(format!("Failed to execute command: {}", e)),
                }
            }
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, input: &ToolInput) -> bool {
        if let Some(cmd) = input.get("command").and_then(|v| v.as_str()) {
            let cmd_lower = cmd.to_lowercase();
            // Read-only commands
            let read_only = cmd.contains("cat")
                || cmd.contains("head")
                || cmd.contains("tail")
                || cmd.contains("ls")
                || cmd.contains("find")
                || cmd.contains("grep")
                || cmd.contains("echo")
                || cmd.contains("pwd");
            read_only
        } else {
            false
        }
    }

    fn is_destructive(&self, input: &ToolInput) -> bool {
        if let Some(cmd) = input.get("command").and_then(|v| v.as_str()) {
            let cmd_lower = cmd.to_lowercase();
            cmd_lower.contains("rm")
                || cmd_lower.contains("del")
                || cmd_lower.contains("wipe")
                || cmd_lower.contains("shutdown")
                || cmd_lower.contains("reboot")
        } else {
            false
        }
    }

    fn requires_permission(&self, input: &ToolInput) -> bool {
        // Non-read-only commands require permission
        !self.is_read_only(input)
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("shell terminal execute test build")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_bash_echo() {
        let tool = BashTool::new();
        let input = json!({"command": "echo hello"});
        let result = tool.execute(input, &ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        ))
        .await;

        assert!(result.is_success());
    }
}

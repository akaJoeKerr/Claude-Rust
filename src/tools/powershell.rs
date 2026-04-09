//! PowerShell execution tool

use crate::permissions::{PermissionChecker, BashSecurityAnalyzer};
use crate::types::permission::BashCommandAnalysis;
use crate::types::ToolContext;
use crate::types::ToolInput;
use crate::types::ToolOutput;
use crate::types::ToolResult;
use crate::types::Tool as ToolTrait;
use crate::types::PermissionMode;
use anyhow::{Result, Context};
use async_trait::async_trait;
use serde_json::json;
use std::process::Stdio;
use tokio::process::Command;

/// PowerShell tool for executing Windows PowerShell commands
pub struct PowerShellTool {
    timeout_secs: u64,
}

impl PowerShellTool {
    pub fn new() -> Self {
        Self {
            timeout_secs: 30,
        }
    }

    pub fn with_timeout(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Execute a PowerShell command as a string
    pub async fn execute_string(&self, command: &str) -> Result<PowerShellOutput> {
        let start_time = std::time::Instant::now();

        tokio::select! {
            result = self.execute_command(command) => {
                let duration_ms = start_time.elapsed().as_millis();
                result.map(|(stdout, stderr, exit_code)| PowerShellOutput {
                    stdout,
                    stderr,
                    exit_code,
                    duration_ms,
                })
            }
            _ = tokio::time::sleep(tokio::time::Duration::from_secs(self.timeout_secs)) => {
                Ok(PowerShellOutput {
                    stdout: String::new(),
                    stderr: format!("Command timed out after {} seconds", self.timeout_secs),
                    exit_code: -1,
                    duration_ms: (self.timeout_secs * 1000) as u128,
                })
            }
        }
    }

    async fn execute_command(&self, command: &str) -> Result<(String, String, i32)> {
        let mut cmd = Command::new("powershell.exe");
        
        // Set PowerShell parameters
        cmd.args([
            "-NoProfile",           // Don't load user profiles
            "-NonInteractive",      // Don't run interactively
            "-Command", command
        ]);

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let output = cmd.output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok((stdout, stderr, exit_code))
    }
    
    /// Analyze PowerShell command safety
    fn check_command_safety(&self, command: &str) -> BashCommandAnalysis {
        let cmd_lower = command.to_lowercase();
        
        // Known destructive patterns specific to PowerShell
        let powershell_destructive_patterns = [
            ("remove-item -r -force", 9),
            ("del -r", 7),
            ("del -f", 8),
            ("rd -r", 7),
            ("rd -f", 8),
            ("clear-content", 6),
            ("out-null", 6),
            ("format-table", 2),  // Warning: may truncate output
        ];
        
        let mut max_severity = 0u8;
        let mut matched_patterns = Vec::new();
        
        for (pattern, severity) in &powershell_destructive_patterns {
            if cmd_lower.contains(pattern) {
                max_severity = max_severity.max(*severity);
                matched_patterns.push(pattern.to_string());
            }
        }
        
        // Cross-platform patterns (same as bash)
        let cross_platform_patterns = [
            "shutdown", "reboot", "restart-service -force",
            "format-volume", "initialize-disk",
        ];
        
        for pattern in &cross_platform_patterns {
            if cmd_lower.contains(pattern) {
                max_severity = max_severity.max(6);
                matched_patterns.push(pattern.to_string());
            }
        }
        
        // Convert severity to safety decision
        if max_severity >= 8 {
            BashCommandAnalysis {
                is_safe: false,
                reason: format!(
                    "PowerShell command contains destructive pattern(s): {}",
                    matched_patterns.join(", ")
                ),
                command: command.to_string(),
                git_reversibility: None,
            }
        } else if max_severity >= 5 {
            BashCommandAnalysis {
                is_safe: true,
                reason: "Command contains potentially dangerous but allowed pattern".to_string(),
                command: command.to_string(),
                git_reversibility: None,
            }
        } else {
            BashCommandAnalysis {
                is_safe: true,
                reason: "No destructive PowerShell patterns detected".to_string(),
                command: command.to_string(),
                git_reversibility: None,
            }
        }
    }
}

impl Default for PowerShellTool {
    fn default() -> Self {
        Self::new()
    }
}

/// Output from PowerShell command execution
#[derive(Debug, Clone, serde::Serialize)]
pub struct PowerShellOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub duration_ms: u128,
}

#[async_trait]
impl ToolTrait for PowerShellTool {
    fn name(&self) -> &'static str {
        "powershell"
    }

    fn description(&self) -> &'static str {
        "Execute a PowerShell command on Windows. Use this for Windows-specific operations, system administration, and .NET related tasks."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The PowerShell command to execute"
                }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let command = input
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'command' field".to_string());

        match command {
            Ok(cmd) => {
                match self.execute_string(cmd).await {
                    Ok(output) => ToolResult::Success(json!(output)),
                    Err(e) => ToolResult::Error(format!("Failed to execute PowerShell command: {}", e)),
                }
            }
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, input: &ToolInput) -> bool {
        if let Some(cmd) = input.get("command").and_then(|v| v.as_str()) {
            let cmd_lower = cmd.to_lowercase();
            // PowerShell read-only commands
            let read_only = cmd.contains("get-")
                || cmd.contains("test-path")
                || cmd.contains("select-string")  // PowerShell grep equivalent
                || cmd.contains("write-host")    // Display to console
                || cmd.contains("out-string")
                || cmd.contains("measure-object");
            read_only
        } else {
            false
        }
    }

    fn is_destructive(&self, input: &ToolInput) -> bool {
        if let Some(cmd) = input.get("command").and_then(|v| v.as_str()) {
            let cmd_lower = cmd.to_lowercase();
            cmd_lower.contains("remove-item")
                || cmd_lower.contains("del -f")
                || cmd_lower.contains("rd -f")
                || cmd_lower.contains("clear-content")
                || cmd_lower.contains("remove-item -force")
                || cmd_lower.contains("stop-process -force")
        } else {
            false
        }
    }

    fn requires_permission(&self, input: &ToolInput) -> bool {
        // Non-read-only commands require permission
        !self.is_read_only(input)
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("powershell windows admin .net system service")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_powershell_echo() {
        let tool = PowerShellTool::new();
        let input = json!({"command": "Write-Host 'Hello'"});
        let result = tool.execute(input, &ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        ))
        .await;

        assert!(result.is_success());
    }

    #[tokio::test]
    async fn test_powershell_read_only() {
        let tool = PowerShellTool::new();
        let input = json!({"command": "Get-Process chrome"});
        let result = tool.execute(input, &ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        ))
        .await;

        assert!(result.is_success());
    }

    #[test]
    fn test_powershell_destructive_detection() {
        let tool = PowerShellTool::new();
        
        // Destructive command
        let input = json!({"command": "Remove-Item -Recurse -Force test"});
        assert!(tool.is_destructive(&input));
        
        // Non-destructive command
        let input = json!({"command": "Get-Item test"});
        assert!(!tool.is_destructive(&input));
    }

    #[test]
    fn test_powershell_safety_analysis() {
        let tool = PowerShellTool::new();
        
        let safe_analysis = tool.check_command_safety("Get-Process");
        assert!(safe_analysis.is_safe);
        
        let dangerous_analysis = tool.check_command_safety("Remove-Item -Recurse -Force test");
        assert!(!dangerous_analysis.is_safe);
    }
}

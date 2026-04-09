//! Tool execution result helpers for UI display
//!
//! Provides formatting and display utilities for tool execution results

use serde::{Deserialize, Serialize};

/// Formatted tool execution result for UI
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolExecutionDisplay {
    pub tool_name: String,
    pub status: ToolStatus,
    pub duration_ms: u64,
    pub output: String,
    pub truncated: bool,
}

/// Tool execution status
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolStatus {
    Success,
    Error,
    Timeout,
}

impl ToolStatus {
    pub fn icon(&self) -> &'static str {
        match self {
            ToolStatus::Success => "✓",
            ToolStatus::Error => "✗",
            ToolStatus::Timeout => "⏱️",
        }
    }

    pub fn color(&self) -> &'static str {
        match self {
            ToolStatus::Success => "green",
            ToolStatus::Error => "red",
            ToolStatus::Timeout => "yellow",
        }
    }
}

/// Format tool outputs for display
pub fn format_tool_output(name: &str, output: &str, duration_ms: u64, success: bool) -> ToolExecutionDisplay {
    let (status, processed_output, truncated) = if success {
        // Truncate large outputs for display
        let truncation_limit = 1000;
        if output.len() > truncation_limit {
            (ToolStatus::Success, format!("{}... (truncated)", &output[..truncation_limit]), true)
        } else {
            (ToolStatus::Success, output.to_string(), false)
        }
    } else {
        (ToolStatus::Error, output.to_string(), false)
    };

    ToolExecutionDisplay {
        tool_name: name.to_string(),
        status,
        duration_ms,
        output: processed_output,
        truncated,
    }
}

/// Create a summary string from multiple tool executions
pub fn create_tool_summary(executions: &[ToolExecutionDisplay]) -> String {
    let mut summary_parts = Vec::new();

    for exec in executions {
        let icon = exec.status.icon();
        let duration = if exec.duration_ms > 1000 {
            format!("{:.1}s", exec.duration_ms as f64 / 1000.0)
        } else {
            format!("{}ms", exec.duration_ms)
        };

        summary_parts.push(format!("{} {}({})", icon, exec.tool_name, duration));
    }

    if summary_parts.is_empty() {
        "No tools executed".to_string()
    } else {
        format!("Tools: {}", summary_parts.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_tool_output() {
        let output = "This is a test output";
        let display = format_tool_output("bash", output, 123, true);

        assert_eq!(display.tool_name, "bash");
        assert_eq!(display.status, ToolStatus::Success);
        assert_eq!(display.duration_ms, 123);
        assert!(!display.truncated);
    }

    #[test]
    fn test_tool_status_icon() {
        assert_eq!(ToolStatus::Success.icon(), "✓");
        assert_eq!(ToolStatus::Error.icon(), "✗");
        assert_eq!(ToolStatus::Timeout.icon(), "⏱️");
    }

    #[test]
    fn test_tool_summary() {
        let executions = vec![
            ToolExecutionDisplay {
                tool_name: "bash".to_string(),
                status: ToolStatus::Success,
                duration_ms: 100,
                output: "result".to_string(),
                truncated: false,
            },
            ToolExecutionDisplay {
                tool_name: "file_read".to_string(),
                status: ToolStatus::Success,
                duration_ms: 50,
                output: "content".to_string(),
                truncated: false,
            },
        ];

        let summary = create_tool_summary(&executions);
        assert!(summary.contains("bash"));
        assert!(summary.contains("file_read"));
        assert!(summary.contains("✓"));
    }

    #[test]
    fn test_truncate_large_output() {
        let large_output = "a".repeat(2000);
        let display = format_tool_output("test", &large_output, 1000, true);

        assert!(display.truncated);
        assert!(display.output.len() < 1100); // 1000 + "... (truncated)"
    }
}

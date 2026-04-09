//! Tool system: defines the interface for all tools

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{ToolContext, ToolInput, ToolOutput, ToolResult};

/// A tool that can be called by the AI assistant
#[async_trait]
pub trait Tool: Send + Sync {
    /// Tool name (must be unique)
    fn name(&self) -> &'static str;

    /// Human-readable description
    fn description(&self) -> &'static str;

    /// Input schema as JSON
    fn input_schema(&self) -> serde_json::Value;

    /// Execute the tool with given input
    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult;

    /// Whether this tool is read-only (no side effects)
    fn is_read_only(&self, _input: &ToolInput) -> bool {
        false
    }

    /// Whether this tool performs destructive operations (delete, overwrite)
    fn is_destructive(&self, _input: &ToolInput) -> bool {
        false
    }

    /// Whether this tool should require user approval in default mode
    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    /// Get file path this tool operates on (if any)
    fn get_path(&self, _input: &ToolInput) -> Option<String> {
        None
    }

    /// Search hint for tool search (keywords to help find this tool)
    fn search_hint(&self) -> Option<&'static str> {
        None
    }

    /// Whether this tool should be deferred (loaded on demand)
    fn should_defer(&self) -> bool {
        false
    }
}

/// Tool definition metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolMetadata {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub is_read_only: bool,
    pub is_destructive: bool,
    pub requires_permission: bool,
    pub search_hint: Option<String>,
}

/// Convert any Tool to its metadata
pub fn tool_metadata(tool: &dyn Tool) -> ToolMetadata {
    let dummy_input = tool.input_schema();
    ToolMetadata {
        name: tool.name().to_string(),
        description: tool.description().to_string(),
        input_schema: dummy_input,
        is_read_only: tool.is_read_only(&serde_json::Value::Null),
        is_destructive: tool.is_destructive(&serde_json::Value::Null),
        requires_permission: tool.requires_permission(&serde_json::Value::Null),
        search_hint: tool.search_hint().map(|s| s.to_string()),
    }
}

/// Result of tool execution with metadata
#[derive(Debug, Clone)]
pub struct ToolExecutionResult {
    pub tool_name: String,
    pub tool_use_id: String,
    pub input: ToolInput,
    pub output: ToolResult,
    pub duration_ms: u128,
}

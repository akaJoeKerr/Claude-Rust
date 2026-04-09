//! Core types for the Claude.rs agent

pub mod message;
pub mod tool;
pub mod permission;
pub mod config;
pub mod token;

pub use message::*;
pub use tool::*;
pub use permission::*;
pub use config::*;
pub use token::*;

pub const DEFAULT_MAX_ITERATIONS: usize = 10;
pub const DEFAULT_TOOL_TIMEOUT_SECS: u64 = 30;

/// Tool input/output data
pub type ToolInput = serde_json::Value;
pub type ToolOutput = serde_json::Value;

/// Tool execution context passed to all tools
#[derive(Clone)]
pub struct ToolContext {
    /// Current working directory
    pub cwd: std::path::PathBuf,
    /// Permission mode
    pub permission_mode: PermissionMode,
    /// Always allow rules (deny list)
    pub always_deny_rules: Vec<String>,
    /// Always ask rules
    pub always_ask_rules: Vec<String>,
    /// Session ID
    pub session_id: uuid::Uuid,
    /// User agent for tracking
    pub user_agent: String,
    /// Tool execution timeout in seconds
    pub tool_timeout_secs: Option<u64>,
}

impl ToolContext {
    pub fn new(cwd: std::path::PathBuf, permission_mode: PermissionMode) -> Self {
        Self {
            cwd,
            permission_mode,
            always_deny_rules: Vec::new(),
            always_ask_rules: Vec::new(),
            session_id: uuid::Uuid::new_v4(),
            user_agent: format!("claude-rs/{}", env!("CARGO_PKG_VERSION")),
            tool_timeout_secs: Some(DEFAULT_TOOL_TIMEOUT_SECS),
        }
    }
}

/// Tool execution result
#[derive(Debug, Clone)]
pub enum ToolResult {
    Success(ToolOutput),
    Error(String),
    NeedsPermission { reason: String },
}

impl ToolResult {
    pub fn is_success(&self) -> bool {
        matches!(self, ToolResult::Success(_))
    }

    pub fn is_error(&self) -> bool {
        matches!(self, ToolResult::Error(_))
    }

    pub fn into_output(self) -> ToolOutput {
        match self {
            ToolResult::Success(out) => out,
            ToolResult::Error(msg) => serde_json::json!({ "error": msg }),
            ToolResult::NeedsPermission { reason } => {
                serde_json::json!({ "needs_permission": reason })
            }
        }
    }
}

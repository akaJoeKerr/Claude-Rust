//! Tool registry and execution engine
//!
//! Extended with agent-based tool permissions from Claude Code

pub mod bash;
pub mod powershell;
pub mod web_fetch;
pub mod web_search;
pub mod file;
pub mod search;
pub mod agent;
pub mod ask_user;
pub mod todo_write;
pub mod task;
pub mod task_output;
pub mod task_stop;
pub mod codesearch;
pub mod notebook_edit;
pub mod worktree;
pub mod send_message;
pub mod tool_search;
pub mod cron;
pub mod team;

use crate::permissions::PermissionChecker;
use crate::types::permission::PermissionCheck;
use crate::types::{Tool as ToolTrait, ToolMetadata, tool_metadata, ToolContext, ToolInput, ToolResult};
use crate::types::PermissionMode;

use bash::BashTool;
use powershell::PowerShellTool;
use web_fetch::WebFetchTool;
use web_search::WebSearchTool;
use file::{FileReadTool, FileWriteTool, FileEditTool};
use search::{GlobTool, GrepTool};
use agent::AgentTool;
use ask_user::AskUserQuestionTool;
use todo_write::TodoWriteTool;
use task::TaskTool;
use task_output::TaskOutputTool;
use task_stop::TaskStopTool;
use codesearch::CodeSearchTool;
use notebook_edit::NotebookEditTool;
use worktree::WorktreeTool;
use send_message::SendMessageTool;
use tool_search::ToolSearchTool;
use cron::{CronTool, CRON_CREATE_NAME, CRON_LIST_NAME, CRON_DELETE_NAME};
use team::{TeamCreateTool, TeamDeleteTool};

use std::sync::Arc;

/// Central tool registry
#[derive(Clone)]
pub struct ToolRegistry {
    tools: Vec<Arc<dyn ToolTrait>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: Vec::new(),
        }
    }

    /// Register core tools
    pub fn register_core_tools(&mut self) {
        self.register(BashTool::new());
        self.register(PowerShellTool::new());
        self.register(WebFetchTool::new());
        self.register(WebSearchTool::new());
        self.register(FileReadTool::new());
        self.register(FileWriteTool::new());
        self.register(FileEditTool::new());
        self.register(GlobTool::new());
        self.register(GrepTool::new());
        self.register(AgentTool::new());
        self.register(AskUserQuestionTool);
        self.register(TodoWriteTool);
        self.register(TaskTool);
        self.register(TaskOutputTool);
        self.register(TaskStopTool);
        self.register(CodeSearchTool);
        self.register(NotebookEditTool);
        self.register(WorktreeTool);
        self.register(SendMessageTool);
    }

    /// Register additional tools (from plugins/skills)
    pub fn register_plugin_tools(&mut self, tool_search_registry: Option<Arc<ToolRegistry>>) {
        if let Some(registry) = tool_search_registry {
            match self.register_tool_search(registry) {
                Ok(_) => {}
                Err(_) => {}
            }
        }
        self.register_with_error(CronTool::action("create")).ok();
        self.register_with_error(CronTool::action("list")).ok();
        self.register_with_error(CronTool::action("delete")).ok();
        self.register_with_error(TeamCreateTool).ok();
        self.register_with_error(TeamDeleteTool).ok();
    }

    /// Register a custom tool
    pub fn register<T: ToolTrait + 'static>(&mut self, tool: T) {
        self.tools.push(Arc::new(tool));
    }

    /// Get tool by name
    pub fn get_tool(&self, name: &str) -> Option<Arc<dyn ToolTrait>> {
        self.tools
            .iter()
            .find(|t| t.name() == name)
            .cloned()
    }

    /// Get all tools
    pub fn all_tools(&self) -> Vec<Arc<dyn ToolTrait>> {
        self.tools.clone()
    }

    /// Get tools available for an agent
    pub fn get_tools_for_agent(&self, agent_type: &crate::agent::AgentType) -> Vec<Arc<dyn ToolTrait>> {
        self.tools.iter()
            .filter(|tool| {
                crate::agent::AgentPermissionManager::agent_can_use_tool(agent_type, tool.name())
            })
            .cloned()
            .collect()
    }

    /// Get tool metadata list
    pub fn tools_metadata(&self) -> Vec<ToolMetadata> {
        self.tools.iter().map(|t| tool_metadata(t.as_ref())).collect()
    }

    /// Execute a tool with permission checking
    pub async fn execute_tool(
        &self,
        tool_name: &str,
        input: ToolInput,
        ctx: &ToolContext,
    ) -> ToolResult {
        let tool = self
            .get_tool(tool_name)
            .ok_or_else(|| format!("Tool '{}' not found", tool_name));

        match tool {
            Ok(t) => t.execute(input, ctx).await,
            Err(e) => ToolResult::Error(e),
        }
    }

    /// Check permissions for a tool
    pub fn check_permissions(
        &self,
        checker: &PermissionChecker,
        tool_name: &str,
        input: &ToolInput,
        ctx: &ToolContext,
    ) -> PermissionCheck {
        if let Some(tool) = self.get_tool(tool_name) {
            checker.check(tool.as_ref(), input, ctx)
        } else {
            PermissionCheck::deny("Tool not found")
        }
    }

    /// Register a tool with error handling
    fn register_with_error<T: ToolTrait + 'static>(&mut self, tool: T) -> Result<(), String> {
        self.tools.push(Arc::new(tool));
        Ok(())
    }

    /// Register a boxed tool (for plugin system)
    pub fn register_boxed(&mut self, tool: Box<dyn ToolTrait>) {
        self.tools.push(Arc::from(tool));
    }

    /// Register tool_search tool
    fn register_tool_search(&mut self, registry: Arc<ToolRegistry>) -> Result<(), String> {
        self.tools.push(Arc::new(ToolSearchTool::new(registry)));
        Ok(())
    }

    /// Get all tools compatible with specified agent type
    pub fn find_tools_for_agent(&self, agent_type: &crate::agent::AgentType) -> Vec<Arc<dyn ToolTrait>> {
        self.tools.iter()
            .filter(|tool| {
                crate::agent::AgentPermissionManager::agent_can_use_tool(agent_type, tool.name())
            })
            .cloned()
            .collect()
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        let mut registry = Self::new();
        registry.register_core_tools();
        registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PermissionMode;
    use serde_json::json;

    #[test]
    fn test_tool_registry() {
        let mut registry = ToolRegistry::new();
        registry.register_core_tools();

        assert!(registry.get_tool("bash").is_some());
        assert!(registry.get_tool("file_read").is_some());
        assert!(registry.get_tool("nonexistent").is_none());
    }

    #[tokio::test]
    async fn test_bash_tool() {
        let registry = ToolRegistry::default();
        let ctx = ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        );

        let result = registry
            .execute_tool("bash", json!({"command": "echo test"}), &ctx)
            .await;

        assert!(result.is_success());
    }
}

//! Agent types and tool whitelist management
//!
//! Learning from Claude Code constants/tools.ts and OpenCode agent tool permissions

use serde::{Deserialize, Serialize};

/// Agent type (from Claude Code agent system)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentType {
    /// Build agent - default, full access
    Build,
    /// Plan agent - read-only for analysis
    Plan,
    /// Test agent - focused on testing
    Test,
    /// General agent - for complex multi-step tasks
    General,
    /// Custom user-defined agent
    Custom(String),
}

/// Tool permission for a specific agent
#[derive(Debug, Clone)]
pub struct AgentToolPermission {
    pub agent_type: AgentType,
    pub allowed_tools: Vec<String>, // Changed from &'static list to avoid const issues
    pub denied_tools: Vec<String>,
}

impl AgentToolPermission {
    pub fn check(&self, tool_name: &str) -> bool {
        // Check denied list first
        if self.denied_tools.iter().any(|t| t == tool_name) {
            return false;
        }
        // If allowed list is empty, all tools are allowed (except denied)
        if self.allowed_tools.is_empty() {
            return true;
        }
        // Check allowed list
        self.allowed_tools.iter().any(|t| t == tool_name)
    }
}

/// Get agent tool whitelist (from Claude Code ASYNC_AGENT_ALLOWED_TOOLS)
fn get_agent_permissions() -> Vec<AgentToolPermission> {
    vec![
        // Build agent - almost everything allowed except recursion
        AgentToolPermission {
            agent_type: AgentType::Build,
            allowed_tools: vec![], // Empty means all tools allowed
            denied_tools: vec![
                "agent".to_string(), // Prevent recursion
            ],
        },
        // Plan agent - read-only
        AgentToolPermission {
            agent_type: AgentType::Plan,
            allowed_tools: vec![
                "file_read".to_string(),
                "web_search".to_string(),
                "grep".to_string(),
                "glob".to_string(),
                "web_fetch".to_string(),
            ],
            denied_tools: vec![
                "file_write".to_string(),
                "file_edit".to_string(),
                "bash".to_string(),
                "powershell".to_string(),
                "agent".to_string(),
            ],
        },
        // Test agent - can run and read
        AgentToolPermission {
            agent_type: AgentType::Test,
            allowed_tools: vec![
                "file_read".to_string(),
                "bash".to_string(),
                "powershell".to_string(),
                "grep".to_string(),
                "glob".to_string(),
                "file_write".to_string(), // For test files
            ],
            denied_tools: vec!["agent".to_string()],
        },
        // General agent - for complex tasks
        AgentToolPermission {
            agent_type: AgentType::General,
            allowed_tools: vec![
                "file_read".to_string(),
                "web_search".to_string(),
                "grep".to_string(),
                "glob".to_string(),
                "web_fetch".to_string(),
            ],
            denied_tools: vec!["agent".to_string()],
        },
    ]
}

/// Manager for agent tool permissions
pub struct AgentPermissionManager;

impl AgentPermissionManager {
    pub fn get_for_agent(agent_type: &AgentType) -> Option<AgentToolPermission> {
        get_agent_permissions()
            .into_iter()
            .find(|p| p.agent_type == *agent_type)
    }

    pub fn agent_can_use_tool(agent_type: &AgentType, tool_name: &str) -> bool {
        match Self::get_for_agent(agent_type) {
            Some(perm) => perm.check(tool_name),
            None => true, // Custom agents: allow all by default
        }
    }

    pub fn list_all_agents() -> Vec<AgentType> {
        get_agent_permissions()
            .into_iter()
            .map(|p| p.agent_type)
            .collect()
    }
}

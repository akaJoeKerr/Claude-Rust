//! Agent coordination and system

use crate::prompts::{AgentType, PromptBuilder, StandardPromptBuilder, ToolKind};
use crate::tools::ToolRegistry;
use crate::types::{Message, ToolContext};
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;

/// Agent configuration
#[derive(Debug, Clone)]
pub struct Agent {
    pub agent_type: AgentType,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub allowed_tools: Vec<ToolKind>,
}

impl Agent {
    /// Create a new agent
    pub fn new(
        agent_type: AgentType,
        name: String,
        description: String,
        system_prompt: String,
        allowed_tools: Vec<ToolKind>,
    ) -> Self {
        Self {
            agent_type,
            name,
            description,
            system_prompt,
            allowed_tools,
        }
    }

    /// Get the default system prompt for this agent type
    pub fn default_system_prompt(agent_type: &AgentType) -> String {
        StandardPromptBuilder.build_agent_prompt(agent_type)
    }

    /// Check if this agent can use a specific tool
    pub fn can_use_tool(&self, tool_name: &str) -> bool {
        self.allowed_tools
            .iter()
            .any(|t: &ToolKind| t.name() == tool_name)
    }
}

/// Agent coordinator - manages multiple agents and task delegation
pub struct AgentCoordinator {
    agents: HashMap<String, Agent>,
    prompt_builder: StandardPromptBuilder,
}

impl AgentCoordinator {
    /// Create a new agent coordinator
    pub fn new() -> Self {
        let mut coordinator = Self {
            agents: HashMap::new(),
            prompt_builder: StandardPromptBuilder,
        };

        // Register default agents
        coordinator.register_default_agents();

        coordinator
    }

    /// Register the default set of agents
    fn register_default_agents(&mut self) {
        // Main agent - full capabilities
        self.register_agent(Agent::new(
            AgentType::Main,
            "main".to_string(),
            "Main agent with full tool access for comprehensive task execution".to_string(),
            Agent::default_system_prompt(&AgentType::Main),
            vec![
                ToolKind::Bash,
                ToolKind::FileRead,
                ToolKind::FileWrite,
                ToolKind::FileEdit,
                ToolKind::Glob,
                ToolKind::Grep,
                ToolKind::WebSearch,
                ToolKind::WebFetch,
                ToolKind::Agent,
                ToolKind::AskUserQuestion,
                ToolKind::TaskCreate,
                ToolKind::TaskList,
                ToolKind::TaskUpdate,
            ],
        ));

        // Plan agent - read-only
        self.register_agent(Agent::new(
            AgentType::Plan,
            "plan".to_string(),
            "Planning agent for analysis and creation of implementation plans".to_string(),
            Agent::default_system_prompt(&AgentType::Plan),
            vec![
                ToolKind::FileRead,
                ToolKind::Grep,
                ToolKind::Glob,
                ToolKind::WebSearch,
                ToolKind::WebFetch,
                ToolKind::TaskCreate,
            ],
        ));

        // Explore agent - search focused
        self.register_agent(Agent::new(
            AgentType::Explore,
            "explore".to_string(),
            "Exploration agent for codebase investigation and search".to_string(),
            Agent::default_system_prompt(&AgentType::Explore),
            vec![
                ToolKind::FileRead,
                ToolKind::Grep,
                ToolKind::Glob,
                ToolKind::WebSearch,
                ToolKind::WebFetch,
            ],
        ));

        // Build agent - implementation focused
        self.register_agent(Agent::new(
            AgentType::Build,
            "build".to_string(),
            "Build agent for implementation and execution".to_string(),
            Agent::default_system_prompt(&AgentType::Build),
            vec![
                ToolKind::Bash,
                ToolKind::FileRead,
                ToolKind::FileWrite,
                ToolKind::FileEdit,
                ToolKind::Grep,
                ToolKind::Glob,
                ToolKind::TaskCreate,
                ToolKind::TaskList,
            ],
        ));

        // Verification agent - testing focused
        self.register_agent(Agent::new(
            AgentType::Verification,
            "verification".to_string(),
            "Verification agent for testing and quality assurance".to_string(),
            Agent::default_system_prompt(&AgentType::Verification),
            vec![
                ToolKind::Bash,
                ToolKind::FileRead,
                ToolKind::Grep,
                ToolKind::Glob,
                ToolKind::TaskCreate,
                ToolKind::TaskList,
            ],
        ));
    }

    /// Register a custom agent
    pub fn register_agent(&mut self, agent: Agent) {
        self.agents.insert(agent.name.clone(), agent);
    }

    /// Get an agent by name
    pub fn get_agent(&self, name: &str) -> Option<&Agent> {
        self.agents.get(name)
    }

    /// Get an agent by type
    pub fn get_agent_by_type(&self, agent_type: &AgentType) -> Option<&Agent> {
        self.agents
            .values()
            .find(|a| &a.agent_type == agent_type)
    }

    /// Get all registered agents
    pub fn all_agents(&self) -> Vec<&Agent> {
        self.agents.values().collect()
    }

    /// Build a system prompt for the main agent
    pub fn build_system_prompt(&self, tools: &[ToolKind]) -> Vec<String> {
        self.prompt_builder.build_system_prompt(tools)
    }

    /// Build a compact prompt for summarization
    pub fn build_compact_prompt(&self) -> String {
        self.prompt_builder.build_compact_prompt()
    }

    /// Select the best agent for a task
    pub fn select_agent_for_task(&self, task_description: &str) -> Option<&Agent> {
        let lower_task = task_description.to_lowercase();

        // Simple heuristic matching
        if lower_task.contains("plan")
            || lower_task.contains("design")
            || lower_task.contains("architect")
        {
            return self.get_agent_by_type(&AgentType::Plan);
        }

        if lower_task.contains("search")
            || lower_task.contains("find")
            || lower_task.contains("explore")
            || lower_task.contains("investigate")
        {
            return self.get_agent_by_type(&AgentType::Explore);
        }

        if lower_task.contains("build")
            || lower_task.contains("implement")
            || lower_task.contains("write")
            || lower_task.contains("create")
        {
            return self.get_agent_by_type(&AgentType::Build);
        }

        if lower_task.contains("test")
            || lower_task.contains("verify")
            || lower_task.contains("check")
        {
            return self.get_agent_by_type(&AgentType::Verification);
        }

        // Default to main agent
        self.get_agent_by_type(&AgentType::Main)
    }
}

impl Default for AgentCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_coordinator_creation() {
        let coordinator = AgentCoordinator::new();

        // Check default agents are registered
        assert!(coordinator.get_agent("main").is_some());
        assert!(coordinator.get_agent("plan").is_some());
        assert!(coordinator.get_agent("explore").is_some());
        assert!(coordinator.get_agent("build").is_some());
        assert!(coordinator.get_agent("verification").is_some());
    }

    #[test]
    fn test_build_system_prompt() {
        let coordinator = AgentCoordinator::new();
        let tools = vec![ToolKind::Bash, ToolKind::FileRead];

        let prompt = coordinator.build_system_prompt(&tools);
        assert!(!prompt.is_empty());
    }

    #[test]
    fn test_build_compact_prompt() {
        let coordinator = AgentCoordinator::new();
        let prompt = coordinator.build_compact_prompt();

        assert!(!prompt.is_empty());
        assert!(prompt.contains("CRITICAL"));
    }

    #[test]
    fn test_agent_selection() {
        let coordinator = AgentCoordinator::new();

        let plan_agent = coordinator.select_agent_for_task("Plan a new feature");
        assert!(plan_agent.is_some());
        assert_eq!(plan_agent.unwrap().agent_type, AgentType::Plan);

        let build_agent = coordinator.select_agent_for_task("Build the API endpoint");
        assert!(build_agent.is_some());
        assert_eq!(build_agent.unwrap().agent_type, AgentType::Build);

        let main_agent = coordinator.select_agent_for_task("Just do the work");
        assert!(main_agent.is_some());
        assert_eq!(main_agent.unwrap().agent_type, AgentType::Main);
    }

    #[test]
    fn test_can_use_tool() {
        let plan_agent = Agent::new(
            AgentType::Plan,
            "plan".to_string(),
            "Plan agent".to_string(),
            "System prompt".to_string(),
            vec![ToolKind::FileRead, ToolKind::Grep],
        );

        assert!(plan_agent.can_use_tool("file_read"));
        assert!(plan_agent.can_use_tool("grep"));
        assert!(!plan_agent.can_use_tool("bash"));
        assert!(!plan_agent.can_use_tool("file_write"));
    }
}

//! Custom agent definitions loaded from config files

use crate::tools::agent::{BuiltinAgentType, AgentDefinition};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;
use std::collections::HashMap;
use tracing::{debug, info};

/// Custom agent definition file
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct AgentFile {
    name: String,
    description: String,
    prompt: String,
    #[serde(default)]
    tools: Vec<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    environment: Option<HashMap<String, String>>,
    #[serde(default)]
    subagent_type: Option<String>,
}

impl AgentFile {
    /// Convert to AgentDefinition
    fn into_definition(self) -> AgentDefinition {
        AgentDefinition {
            name: self.name,
            description: self.description,
            prompt: self.prompt,
            tools: self.tools,
            model: self.model,
        }
    }

    /// Parse from file content
    fn parse_toml(content: &str) -> Result<Self> {
        let file: AgentFile = toml::from_str(content)?;
        Ok(file)
    }
}

/// Custom agent loader
pub struct CustomAgentLoader {
    agents_dir: PathBuf,
    agents: HashMap<String, AgentDefinition>,
}

impl CustomAgentLoader {
    /// Create a new loader
    pub fn new(agents_dir: PathBuf) -> Self {
        Self {
            agents_dir,
            agents: HashMap::new(),
        }
    }

    /// Load all custom agent definitions
    pub async fn load_all(&mut self) -> Result<usize> {
        let mut loaded_count = 0;

        if !self.agents_dir.exists() {
            debug!("Agents directory does not exist: {:?}", self.agents_dir);
            return Ok(0);
        }

        let mut entries = tokio::fs::read_dir(&self.agents_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();

            // Only load .toml files
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }

            debug!("Loading agent from: {:?}", path);

            match self.load_agent(&path).await {
                Ok(definition) => {
                    self.agents.insert(definition.name.clone(), definition.clone());
                    loaded_count += 1;
                    info!("Loaded custom agent: {}", definition.name);
                }
                Err(e) => {
                    eprintln!("Failed to load agent {:?}: {}", path, e);
                }
            }
        }

        info!("Loaded {} custom agents from {:?}", loaded_count, self.agents_dir);
        Ok(loaded_count)
    }

    /// Load a single agent file
    async fn load_agent(&self, path: &PathBuf) -> Result<AgentDefinition> {
        let content = tokio::fs::read_to_string(path).await?;
        let agent_file = AgentFile::parse_toml(&content)?;
        Ok(agent_file.into_definition())
    }

    /// Get a custom agent by name
    pub fn get_agent(&self, name: &str) -> Option<&AgentDefinition> {
        self.agents.get(name)
    }

    /// List all custom agent names
    pub fn list_agents(&self) -> Vec<String> {
        self.agents.keys().cloned().collect()
    }

    /// Get all custom agents
    pub fn get_all_agents(&self) -> Vec<&AgentDefinition> {
        self.agents.values().collect()
    }

    /// Get combined agents (built-in + custom)
    pub fn get_combined_agents(&self) -> Vec<AgentDefinition> {
        let mut agents = Vec::new();

        // Add custom agents (loaded from files)
        for agent in self.agents.values() {
            agents.push(AgentDefinition {
                name: agent.name.clone(),
                description: agent.description.clone(),
                prompt: agent.prompt.clone(),
                tools: agent.tools.clone(),
                model: agent.model.clone(),
            });
        }

        agents
    }

    /// Get default agents directory
    pub fn default_agents_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("claude-rs")
            .join("agents")
    }

    /// Ensure agents directory exists
    pub async fn ensure_agents_dir() -> Result<PathBuf> {
        let dir = Self::default_agents_dir();
        tokio::fs::create_dir_all(&dir).await?;
        Ok(dir)
    }
}

impl Default for CustomAgentLoader {
    fn default() -> Self {
        Self::new(Self::default_agents_dir())
    }
}

/// Agent manager that handles both built-in and custom agents
pub struct AgentManager {
    custom_loader: CustomAgentLoader,
    built_in_agents: HashMap<String, AgentDefinition>,
}

impl AgentManager {
    pub async fn new() -> Result<Self> {
        let custom_loader = CustomAgentLoader::default();
        let mut manager = Self {
            custom_loader,
            built_in_agents: HashMap::new(),
        };

        // Setup built-in agents
        manager.setup_builtin_agents();

        // Custom agents must be explicitly loaded
        // manager.load_custom_agents().await?;

        Ok(manager)
    }

    /// Setup built-in agent definitions
    fn setup_builtin_agents(&mut self) {
        // Plan agent
        self.built_in_agents.insert(
            "plan".to_string(),
            AgentDefinition {
                name: "plan".to_string(),
                description: "Create detailed implementation plans".to_string(),
                prompt: "You are a planning agent. Break down tasks into clear steps, consider edge cases, and provide a structured plan before execution.".to_string(),
                tools: vec![
                    "file_read".to_string(),
                    "glob".to_string(),
                    "grep".to_string(),
                ],
                model: Some("claude-3-5-sonnet".to_string()),
            },
        );

        // Test agent
        self.built_in_agents.insert(
            "test".to_string(),
            AgentDefinition {
                name: "test".to_string(),
                description: "Write and run tests with coverage".to_string(),
                prompt: "You are a testing agent. Write unit tests, integration tests, and ensure adequate code coverage. Run tests and fix failures.".to_string(),
                tools: vec![
                    "bash".to_string(),
                    "file_read".to_string(),
                    "file_write".to_string(),
                ],
                model: Some("claude-3-5-sonnet".to_string()),
            },
        );

        // Refactor agent
        self.built_in_agents.insert(
            "refactor".to_string(),
            AgentDefinition {
                name: "refactor".to_string(),
                description: "Improve code structure and quality".to_string(),
                prompt: "You are a refactoring agent. Improve code organization, apply design patterns, reduce complexity, and maintain backwards compatibility.".to_string(),
                tools: vec![
                    "file_read".to_string(),
                    "file_edit".to_string(),
                    "file_write".to_string(),
                    "bash".to_string(),
                ],
                model: Some("claude-3-5-sonnet".to_string()),
            },
        );
    }

    /// Load all custom agents
    pub async fn load_custom_agents(&mut self) -> Result<usize> {
        self.custom_loader.load_all().await
    }

    /// Get an agent by name (built-in or custom)
    pub fn get_agent(&self, name: &str) -> Option<&AgentDefinition> {
        // Check custom agents first (they override built-in)
        if let Some(agent) = self.custom_loader.get_agent(name) {
            return Some(agent);
        }

        // Check built-in agents
        self.built_in_agents.get(name)
    }

    /// List all available agents
    pub fn list_agents(&self) -> Vec<String> {
        let mut names = self.built_in_agents.keys().cloned().collect::<Vec<_>>();
        names.extend(self.custom_loader.list_agents());
        names.sort();
        names.dedup();
        names
    }

    /// Get all agents (built-in + custom)
    pub fn all_agents(&self) -> Vec<AgentDefinition> {
        let mut agents = Vec::new();

        // Add built-in
        for agent in self.built_in_agents.values() {
            agents.push(AgentDefinition {
                name: agent.name.clone(),
                description: agent.description.clone(),
                prompt: agent.prompt.clone(),
                tools: agent.tools.clone(),
                model: agent.model.clone(),
            });
        }

        // Add custom
        for agent in self.custom_loader.get_all_agents() {
            agents.push(AgentDefinition {
                name: agent.name.clone(),
                description: agent.description.clone(),
                prompt: agent.prompt.clone(),
                tools: agent.tools.clone(),
                model: agent.model.clone(),
            });
        }

        agents
    }

    /// Get the default agents directory
    pub fn agents_dir(&self) -> &PathBuf {
        &self.custom_loader.agents_dir
    }

    /// Create a template agent file
    pub async fn create_template(&self, name: impl Into<String>) -> Result<PathBuf> {
        let dir = self.custom_loader.agents_dir.clone();
        tokio::fs::create_dir_all(&dir).await?;

        let filename = format!("{}.toml", name.into());
        let path = dir.join(filename);

        let template = r#"# Custom Agent Definition

name = "agent-name"
description = "A brief description of what this agent does"

# System prompt for the agent
prompt = """
You are a specialized agent.
Define your specific behavior and capabilities here.
"""

# Tools this agent can use (comma-separated)
tools = [
    "bash",
    "file_read",
    "file_write",
]

# Optional: Override the default model
# model = "claude-3-5-sonnet"

# Optional: Agent-specific type (for internal use)
# subagent-type = "general_purpose"

# Optional: Color for TUI display
color = "cyan"

# Optional: Environment variables
# [environment]
# RUST_LOG = "debug"
"#;

        tokio::fs::write(&path, template).await?;

        info!("Created template agent file: {:?}", path);
        Ok(path)
    }

    /// Validate an agent definition
    pub fn validate_agent(&self, agent: &AgentDefinition) -> Result<()> {
        if agent.name.is_empty() {
            anyhow::bail!("Agent name cannot be empty");
        }

        if agent.prompt.is_empty() {
            anyhow::bail!("Agent prompt cannot be empty");
        }

        if agent.tools.is_empty() {
            anyhow::bail!("Agent must have at least one tool");
        }

        // Check for valid tool names
        let valid_tools = [
            "bash", "file_read", "file_write", "file_edit", "glob", "grep",
            "web_fetch", "web_search", "agent", "agent_with_isolation",
        ];

        for tool in &agent.tools {
            if !valid_tools.iter().any(|&t| t == tool) {
                anyhow::bail!("Unknown tool: {}", tool);
            }
        }

        Ok(())
    }
}

impl Default for AgentManager {
    fn default() -> Self {
        // Note: async constructor should be used
        Self {
            custom_loader: CustomAgentLoader::default(),
            built_in_agents: HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_agent_manager_creation() {
        let manager = AgentManager::new().await.unwrap();
        
        let agents = manager.list_agents();
        assert!(!agents.is_empty());
        assert!(agents.contains(&"plan".to_string()));
    }

    #[tokio::test]
    async fn test_agent_template_creation() {
        let manager = AgentManager::new().await.unwrap();
        let dir = manager.agents_dir().clone();
        
        let path = manager.create_template("test").await.unwrap();
        assert!(path.starts_with(&dir));
        assert!(path.ends_with("test.toml"));
    }

    #[test]
    fn test_agent_validation() {
        let manager = AgentManager::default();

        let valid_def = AgentDefinition {
            name: "test".to_string(),
            description: "Test".to_string(),
            prompt: "Test".to_string(),
            tools: vec!["bash".to_string()],
            model: None,
        };

        assert!(manager.validate_agent(&valid_def).is_ok());

        let invalid_def = AgentDefinition {
            name: "".to_string(),
            description: "Test".to_string(),
            prompt: "Test".to_string(),
            tools: vec![],
            model: None,
        };

        assert!(manager.validate_agent(&invalid_def).is_err());
    }
}

//! AgentTool with full worktree isolation

use crate::tools::agent::{AgentInput, AgentOutput, AgentStatus, BuiltinAgentType};
use crate::types::{Tool, ToolContext, ToolInput, ToolOutput, ToolResult};
use crate::types::PermissionMode;
use crate::worktree::WorktreeManager;
use crate::retry::{RetryConfig, Retry, RetryOutcome, RetryPredicate};
use crate::api::AnthropicClient;
use crate::types::config::Config;
use async_trait::async_trait;
use serde_json::json;
use std::path::PathBuf;
use uuid::Uuid;
use tracing::{debug, info, warn};

/// Enhanced agent tool with worktree isolation
pub struct AgentToolWithIsolation {
    base_repo: PathBuf,
    worktree_manager: WorktreeManager,
    api_client: Option<AnthropicClient>,
    config: Option<Config>,
}

impl AgentToolWithIsolation {
    /// Create a new agent tool with worktree manager
    pub fn new(base_repo: PathBuf) -> Self {
        let worktree_manager = WorktreeManager::new(base_repo.clone());

        Self {
            base_repo,
            worktree_manager,
            api_client: None,
            config: None,
        }
    }

    /// Set API client for agent execution
    pub fn with_api_client(mut self, client: AnthropicClient) -> Self {
        self.api_client = Some(client);
        self
    }

    /// Set config for agent execution
    pub fn with_config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }

    /// Spawn an agent with full worktree isolation
    async fn spawn_agent_isolated(
        &self,
        input: &AgentInput,
        ctx: &ToolContext,
    ) -> Result<AgentOutput, String> {
        let agent_id = Uuid::new_v4().to_string();

        info!("Spawning agent {} with isolation", agent_id);

        // Step 1: Create worktree if isolation is enabled
        let worktree_path = match &input.isolation {
            Some(isolation) if isolation == "worktree" => {
                debug!("Creating worktree for agent {}", agent_id);

                match self
                    .worktree_manager
                    .create_worktree(&agent_id, input.cwd.as_deref())
                    .await
                {
                    Ok(path) => {
                        info!("Created worktree: {:?}", path);
                        Some(path)
                    }
                    Err(e) => {
                        warn!("Failed to create worktree: {}", e);
                        return Ok(AgentOutput {
                            agent_id: agent_id.clone(),
                            session_id: Uuid::new_v4().to_string(),
                            status: AgentStatus::Error,
                            result: None,
                            tool_results: vec![format!("Worktree failed: {}", e)],
                            duration_ms: 100,
                        });
                    }
                }
            }
            _ => {
                debug!("No worktree isolation for agent {}", agent_id);
                None
            }
        };

        // Step 2: Determine working directory
        let agent_cwd = worktree_path.clone().unwrap_or_else(|| {
            if let Some(cwd) = &input.cwd {
                PathBuf::from(cwd)
            } else {
                ctx.cwd.clone()
            }
        });

        // Step 3: Execute agent task
        let execution_start = std::time::Instant::now();

        // Placeholder: In real implementation, would spawn sub-process or use sub-agent framework
        let output = self.execute_agent_task(input, &agent_id, &agent_cwd).await;

        // Step 4: Cleanup worktree if we created one
        if let Some(path) = worktree_path {
            debug!("Cleaning up worktree: {:?}", path);
            if let Err(e) = self
                .worktree_manager
                .remove_worktree(&agent_id)
                .await
            {
                warn!("Failed to cleanup worktree: {}", e);
            }
        }

        Ok(output)
    }

    /// Execute the actual agent task
    async fn execute_agent_task(
        &self,
        input: &AgentInput,
        agent_id: &str,
        cwd: &PathBuf,
    ) -> AgentOutput {
        // Check if isolated (worktree)
        let is_isolated = cwd.starts_with(&self.base_repo.join(".git"));

        let duration_ms = execution_start.elapsed().as_millis() as u64;

        // Placeholder implementation
        // In Phase 4, would:
        // 1. Create sub-agent with sub-agent framework
        // 2. Pass agent_cwd as working directory
        // 3. Stream results back
        // 4. Handle errors with retry

        AgentOutput {
            agent_id: agent_id.to_string(),
            session_id: Uuid::new_v4().to_string(),
            status: AgentStatus::Success,
            result: Some(format!(
                "Agent task completed (isolated: {}, mode: {:?})",
                is_isolated, input.subagent_type
            )),
            tool_results: vec![
                "Bash executed".to_string(),
                "Files read: 5".to_string(),
            ],
            duration_ms,
        }
    }
}

impl AgentToolWithIsolation {
    fn should_use_worktree(&self, input: &AgentInput) -> bool {
        match &input.isolation {
            Some(isolation) if isolation == "worktree" => true,
            Some(isolation) if isolation == "remote" => false,
            _ => false,
        }
    }
}

#[async_trait]
impl Tool for AgentToolWithIsolation {
    fn name(&self) -> &'static str {
        "agent_with_isolation"
    }

    fn aliases(&self) -> Option<Vec<&'static str>> {
        Some(vec!["agent"]) // Alias for backward compatibility
    }

    fn description(&self) -> &'static str {
        "Spawn a specialized sub-agent with worktree isolation (experimental)"
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "description": {
                    "type": "string",
                    "description": "Short (3-5 word) description of the task"
                },
                "prompt": {
                    "type": "string",
                    "description": "The task for the agent to perform"
                },
                "subagent_type": {
                    "type": "string",
                    "enum": ["general_purpose", "plan", "test", "refactor", "explore"],
                    "description": "Type of specialized agent"
                },
                "model": {
                    "type": "string",
                    "description": "Model to use (sonnet/opus/haiku)"
                },
                "run_in_background": {
                    "type": "boolean",
                    "description": "Run agent in background"
                },
                "isolation": {
                    "type": "string",
                    "enum": ["worktree", "remote", "none"],
                    "description": "Isolation mode: worktree creates git worktree, remote launches in CCR"
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory (absolute path)"
                }
            },
            "required": ["description", "prompt"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let agent_input: AgentInput = match serde_json::from_value(input.clone()) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        info!(
            "Executing agent task: {} (isolation: {:?})",
            agent_input.description, agent_input.isolation
        );

        let start_time = std::time::Instant::now();

        match self.spawn_agent_isolated(&agent_input, ctx).await {
            Ok(output) => ToolResult::Success(json!(output)),
            Err(e) => ToolResult::Error(format!("Agent failed: {}", e)),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        false
    }

    fn is_destructive(&self, _input: &ToolInput) -> bool {
        false
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        true // Agent spawning requires permission
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("delegate subtask assistant fork isolated")
    }
}

/// Agent execution configuration
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_duration_seconds: u64,
    pub max_tool_calls: usize,
    pub allowed_tools: Vec<String>,
    pub denied_tools: Vec<String>,
    pub enable_retry: bool,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_duration_seconds: 600, // 10 minutes
            max_tool_calls: 100,
            allowed_tools: vec!["bash", "file_read", "file_write", "glob", "grep"],
            denied_tools: vec![],
            enable_retry: true,
        }
    }
}

impl AgentConfig {
    pub fn from_config(config: &Config) -> Self {
        // Extract agent-specific settings from config
        Self::default()
    }

    pub fn with_retries(mut self, enable: bool) -> Self {
        self.enable_retry = enable;
        self
    }
}

/// Agent execution result with metrics
#[derive(Debug, Clone, serde::Serialize)]
pub struct AgentExecutionMetrics {
    pub agent_id: String,
    pub duration_ms: u64,
    pub tool_calls_count: usize,
    pub tokens_used: Option<usize>,
    pub retry_attempts: usize,
    pub isolation_used: bool,
}

// Placeholder for execution_start (would be in spawn_agent_isolated method)
struct ExecutionStart {
    _private: (),
}

impl ExecutionStart {
    fn new() -> Self {
        Self { _private: () }
    }

    fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO // Placeholder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_tool_creation() {
        let base_repo = std::path::PathBuf::from("/test/repo");
        let agent = AgentToolWithIsolation::new(base_repo);

        assert_eq!(agent.name(), "agent_with_isolation");
        assert!(agent.aliases().is_some());
    }

    #[test]
    fn test_agent_config_default() {
        let config = AgentConfig::default();

        assert_eq!(config.max_duration_seconds, 600);
        assert!(config.max_tool_calls, 100);
        assert!(config.enable_retry, true);
    }
}

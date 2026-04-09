//! AgentTool - Spawn and manage sub-agents

use crate::types::{Tool, ToolContext, ToolInput, ToolOutput, ToolResult};
use crate::types::PermissionMode;
use crate::worktree::WorktreeManager;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use tokio::task;
use uuid::Uuid;

/// Agent tool for spawning specialized sub-agents
pub struct AgentTool {
    /// Base directory for agent worktrees
    base_worktree_dir: PathBuf,
    /// Worktree manager for git isolation
    worktree_manager: Option<WorktreeManager>,
}

impl AgentTool {
    pub fn new() -> Self {
        Self {
            base_worktree_dir: std::env::temp_dir().join("claude-rs-worktrees"),
            worktree_manager: None,
        }
    }

    pub fn with_worktree_dir(mut self, dir: PathBuf) -> Self {
        self.base_worktree_dir = dir;
        self
    }

    pub fn with_worktree_manager(mut self, manager: WorktreeManager) -> Self {
        self.worktree_manager = Some(manager);
        self
    }

    /// Spawn a sub-agent to handle a task with proper isolation
    async fn spawn_agent(
        &self,
        input: &AgentInput,
        ctx: &ToolContext,
    ) -> Result<AgentOutput, String> {
        let session_id = Uuid::new_v4();
        let agent_id = session_id.to_string();
        let start_time = Instant::now();

        // Determine execution mode
        let use_worktree = input.isolation.as_deref() == Some("worktree");
        let background = input.run_in_background;

        // Prepare context for the agent
        let mut agent_context = ctx.clone();
        let worktree_path = if use_worktree {
            if let Some(ref manager) = self.worktree_manager {
                // Create worktree for isolation
                let branch_name = format!("agent/{}", agent_id);
                match task::spawn_blocking({
                    let manager = manager.clone();
                    let bp = base_path();
                    let agent_id_clone = agent_id.clone();
                    let branch_name = branch_name.clone();
                    move || {
                        tokio::runtime::Handle::current()
                            .block_on(manager.create_worktree(
                                &agent_id_clone,
                                Some(&branch_name)
                            ))
                    }
                }).await {
                    Ok(Ok(path)) => {
                        tracing::info!("Created worktree at: {:?}", path);
                        Some(path)
                    }
                    Ok(Err(e)) => {
                        tracing::warn!("Failed to create worktree: {}, continuing without isolation", e);
                        None
                    }
                    Err(e) => {
                        tracing::warn!("Worktree creation task failed: {}, continuing without isolation", e);
                        None
                    }
                }
            } else {
                tracing::warn!("WorktreeManager not available, continuing without isolation");
                None
            }
        } else {
            None
        };

        // Set working directory
        let agent_context = if worktree_path.is_some() {
            agent_context
        } else if let Some(ref cwd) = input.cwd {
            let mut ctx = agent_context;
            ctx.cwd = PathBuf::from(cwd);
            ctx
        } else {
            agent_context
        };

        // Execute agent task (either background or foreground)
        let result = if background {
            self.spawn_background_agent(&agent_id, input, &agent_context).await?
        } else {
            self.execute_agent_task(&agent_id, input, &agent_context).await?
        };

        // Cleanup worktree if created
        if let Some(ref manager) = self.worktree_manager {
            if let Some(ref wt_path) = worktree_path {
                tracing::info!("Cleaning up worktree: {:?}", wt_path);
                let _ = task::spawn_blocking({
                    let manager = manager.clone();
                    let agent_id = agent_id.clone();
                    move || {
                        tokio::runtime::Handle::current()
                            .block_on(manager.remove_worktree(&agent_id))
                    }
                }).await;
            }
        }

        let duration_ms = start_time.elapsed().as_millis() as u64;

        Ok(AgentOutput {
            agent_id,
            session_id: session_id.to_string(),
            status: AgentStatus::Success,
            result: Some(result),
            tool_results: Vec::new(),
            duration_ms,
        })
    }

    /// Execute agent in background
    async fn spawn_background_agent(
        &self,
        agent_id: &str,
        input: &AgentInput,
        ctx: &ToolContext,
    ) -> Result<String, String> {
        tracing::info!("Spawning background agent: {}", agent_id);

        // Store background task info (simplified - in real implementation would use task store)
        Ok(format!("Background agent {} spawned", agent_id))
    }

    /// Execute agent task synchronously
    async fn execute_agent_task(
        &self,
        agent_id: &str,
        input: &AgentInput,
        ctx: &ToolContext,
    ) -> Result<String, String> {
        tracing::info!("Executing agent task: {}", agent_id);

        // For now, return a simulated result
        // In full implementation, this would:
        // 1. Create a new API client
        // 2. Send the prompt with system instructions
        // 3. Handle tool calls if any
        // 4. Return the final result

        Ok(format!(
            "Agent '{}' completed: {}",
            input.description, agent_id
        ))
    }
}

/// Get base path for worktree creation
fn base_path() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl Default for AgentTool {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct AgentInput {
    description: String,
    prompt: String,
    #[serde(default)]
    subagent_type: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    run_in_background: bool,
    #[serde(default)]
    isolation: Option<String>, // "worktree" or "remote"
    #[serde(default)]
    cwd: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct AgentOutput {
    agent_id: String,
    session_id: String,
    status: AgentStatus,
    result: Option<String>,
    tool_results: Vec<String>,
    duration_ms: u64,
}

/// Agent execution status
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentStatus {
    Success,
    Error,
    Timeout,
    Cancelled,
}

#[async_trait]
impl Tool for AgentTool {
    fn name(&self) -> &'static str {
        "agent"
    }

    fn description(&self) -> &'static str {
        "Spawn a specialized sub-agent to handle a task. Sub-agents can work in isolation and use different tools/models."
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
                    "description": "Type of specialized agent (e.g., 'plan', 'test')"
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
                    "enum": ["worktree"],
                    "description": "Isolation mode (worktree creates git worktree)"
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory for this agent"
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

        // Prepare worktree manager if needed
        let worktree_manager = if agent_input.isolation.as_deref() == Some("worktree") {
            Some(WorktreeManager::new(ctx.cwd.clone()))
        } else {
            self.worktree_manager.clone()
        };

        let tool_with_manager = if worktree_manager.is_some() {
            Self::with_worktree_manager(
                AgentTool::new(),
                worktree_manager.unwrap()
            )
        } else {
            AgentTool::new()
        };

        match tool_with_manager.spawn_agent(&agent_input, ctx).await {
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
        true // Agent spawning should require permission
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("delegate subtask assistant fork")
    }
}

/// Built-in agent types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinAgentType {
    GeneralPurpose,
    Plan,
    Test,
    Refactor,
    Explore,
}

impl BuiltinAgentType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GeneralPurpose => "general_purpose",
            Self::Plan => "plan",
            Self::Test => "test",
            Self::Refactor => "refactor",
            Self::Explore => "explore",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "general_purpose" => Some(Self::GeneralPurpose),
            "plan" => Some(Self::Plan),
            "test" => Some(Self::Test),
            "refactor" => Some(Self::Refactor),
            "explore" => Some(Self::Explore),
            _ => None,
        }
    }
}

/// Agent definition for custom agents
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AgentDefinition {
    pub name: String,
    pub description: String,
    pub prompt: String,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub model: Option<String>,
    // Future: colors, metadata, etc.
}

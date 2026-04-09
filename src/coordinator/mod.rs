//! Coordinator - multi-agent coordination system
//!
//! Learning from Claude Code coordinator/coordinatorMode.ts
//! Manages task distribution, parallel execution, and result aggregation

use crate::agent::{AgentType, AgentPermissionManager};
use crate::tools::ToolRegistry;
use crate::types::{ToolContext, ToolResult, message::Message};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// Task for an agent to execute
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoordinatorTask {
    pub id: String,
    pub description: String,
    pub prompt: String,
    pub agent_type: AgentType,
    pub priority: TaskPriority,
    pub depends_on: Vec<String>,  // Dependencies (task IDs)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskPriority {
    High,
    Medium,
    Low,
}

/// Result from a task execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskResult {
    pub task_id: String,
    pub agent_type: AgentType,
    pub result: String,
    pub tool_calls: Vec<String>,
    pub duration_ms: u64,
    pub success: bool,
}

/// Coordinator state
pub struct Coordinator {
    tool_registry: ToolRegistry,
    active_tasks: HashMap<String, CoordinatorTask>,
    completed_tasks: HashMap<String, TaskResult>,
    task_queue: Vec<CoordinatorTask>,
}

impl Coordinator {
    pub fn new(tool_registry: ToolRegistry) -> Self {
        Self {
            tool_registry,
            active_tasks: HashMap::new(),
            completed_tasks: HashMap::new(),
            task_queue: Vec::new(),
        }
    }

    /// Submit a task for execution
    pub fn submit_task(&mut self, task: CoordinatorTask) {
        self.task_queue.push(task);
    }

    /// Get tasks ready for execution (no unmet dependencies)
    pub fn get_ready_tasks(&self) -> Vec<CoordinatorTask> {
        self.task_queue
            .iter()
            .filter(|task| {
                task.depends_on.iter().all(|dep_id| {
                    self.completed_tasks.contains_key(dep_id)
                })
            })
            .cloned()
            .collect()
    }

    /// Execute a task with appropriate agent
    pub async fn execute_task(
        &mut self,
        task: &CoordinatorTask,
        ctx: &ToolContext,
    ) -> Result<TaskResult> {
        let start = std::time::Instant::now();

        // Get tools allowed for this agent
        let allowed_tools = self.tool_registry.get_tools_for_agent(&task.agent_type);

        // Execute task (simplified - in real implementation would spawn sub-agent)
        let result = format!("Task '{}' completed by {:?} agent", task.description, task.agent_type);

        let duration = start.elapsed().as_millis() as u64;

        Ok(TaskResult {
            task_id: task.id.clone(),
            agent_type: task.agent_type.clone(),
            result,
            tool_calls: Vec::new(),
            duration_ms: duration,
            success: true,
        })
    }

    /// Mark task as completed
    pub fn complete_task(&mut self, result: TaskResult) {
        let task_id = result.task_id.clone();
        self.active_tasks.remove(&task_id);
        self.completed_tasks.insert(task_id, result);
    }

    /// Get completed results for dependencies
    pub fn dependency_results(&self, task: &CoordinatorTask) -> Vec<&TaskResult> {
        task.depends_on
            .iter()
            .filter_map(|dep_id| self.completed_tasks.get(dep_id))
            .collect()
    }

    /// Check if all tasks are completed
    pub fn all_completed(&self) -> bool {
        self.task_queue.iter().all(|task| {
            self.completed_tasks.contains_key(&task.id)
        })
    }

    /// Get all task results
    pub fn all_results(&self) -> Vec<&TaskResult> {
        self.completed_tasks.values().collect()
    }
}

impl Default for Coordinator {
    fn default() -> Self {
        Self::new(ToolRegistry::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_task_dependencies() {
        let mut coordinator = Coordinator::default();

        let task1 = CoordinatorTask {
            id: "task1".to_string(),
            description: "This is task 1".to_string(),
            prompt: "".to_string(),
            agent_type: AgentType::Build,
            priority: TaskPriority::High,
            depends_on: vec![],
        };

        let task2 = CoordinatorTask {
            id: "task2".to_string(),
            description: "This is task 2".to_string(),
            prompt: "".to_string(),
            agent_type: AgentType::Plan,
            priority: TaskPriority::Medium,
            depends_on: vec!["task1".to_string()],
        };

        coordinator.submit_task(task1);
        coordinator.submit_task(task2);

        let ready = coordinator.get_ready_tasks();
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].id, "task1");
    }
}

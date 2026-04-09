//! Task management system for agent planning and tracking
//!
//! This module provides a structured way to create, track, and manage tasks
//! within an agent workflow, inspired by Claude Code's TaskCreate tool.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use uuid::Uuid;

/// Task status
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    /// Task is pending and hasn't started
    Pending,
    /// Task is currently being worked on
    InProgress,
    /// Task was completed successfully
    Completed,
    /// Task failed and needs attention
    Failed,
}

impl fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskStatus::Pending => write!(f, "pending"),
            TaskStatus::InProgress => write!(f, "in_progress"),
            TaskStatus::Completed => write!(f, "completed"),
            TaskStatus::Failed => write!(f, "failed"),
        }
    }
}

/// A task that can be tracked and managed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    /// Unique task identifier
    pub id: String,
    /// Brief, actionable title in imperative form
    pub subject: String,
    /// Detailed description of what needs to be done
    pub description: String,
    /// Current status
    pub status: TaskStatus,
    /// Active form to show in spinner during work
    pub active_form: Option<String>,
    /// Tasks blocked by this task
    #[serde(default)]
    pub blocks: Vec<String>,
    /// IDs of tasks blocking this task
    #[serde(default)]
    pub blocked_by: Vec<String>,
    /// Additional metadata
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

impl Task {
    /// Create a new task
    pub fn new(subject: impl Into<String>) -> Self {
        let id = Uuid::new_v4().to_string();
        Self {
            id,
            subject: subject.into(),
            description: String::new(),
            status: TaskStatus::Pending,
            active_form: None,
            blocks: Vec::new(),
            blocked_by: Vec::new(),
            metadata: HashMap::new(),
        }
    }

    /// Set the description
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Set the active form
    pub fn with_active_form(mut self, active_form: impl Into<String>) -> Self {
        self.active_form = Some(active_form.into());
        self
    }

    /// Add a task that this task blocks
    pub fn blocks(mut self, task_id: impl Into<String>) -> Self {
        self.blocks.push(task_id.into());
        self
    }

    /// Add a task ID that blocks this task
    pub fn blocked_by(mut self, task_id: impl Into<String>) -> Self {
        self.blocked_by.push(task_id.into());
        self
    }

    /// Add metadata
    pub fn with_metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    /// Set the status
    pub fn set_status(&mut self, status: TaskStatus) {
        self.status = status;
    }

    /// Check if task can be started (no blocking tasks)
    pub fn can_start(&self) -> bool {
        self.blocked_by.is_empty() && self.status == TaskStatus::Pending
    }

    /// Check if task is done
    pub fn is_done(&self) -> bool {
        self.status == TaskStatus::Completed
    }

    /// Check if task is blocked
    pub fn is_blocked(&self) -> bool {
        !self.blocked_by.is_empty()
    }
}

/// Task manager for tracking and organizing tasks
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskManager {
    /// All tasks indexed by ID
    tasks: HashMap<String, Task>,
    /// Next ID to assign
    next_id: usize,
}

impl TaskManager {
    /// Create a new task manager
    pub fn new() -> Self {
        Self {
            tasks: HashMap::new(),
            next_id: 1,
        }
    }

    /// Add a task to the manager
    pub fn add_task(&mut self, task: Task) -> String {
        let id = task.id.clone();
        self.tasks.insert(id.clone(), task);
        id
    }

    /// Get a task by ID
    pub fn get_task(&self, id: &str) -> Option<&Task> {
        self.tasks.get(id)
    }

    /// Get a mutable task by ID
    pub fn get_task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.get_mut(id)
    }

    /// Update a task's status
    pub fn update_status(&mut self, id: &str, status: TaskStatus) -> Result<(), String> {
        match self.tasks.get_mut(id) {
            Some(task) => {
                task.set_status(status);
                Ok(())
            }
            None => Err(format!("Task '{}' not found", id)),
        }
    }

    /// Mark a task as in progress
    pub fn start_task(&mut self, id: &str) -> Result<(), String> {
        self.update_status(id, TaskStatus::InProgress)
    }

    /// Mark a task as completed
    pub fn complete_task(&mut self, id: &str) -> Result<(), String> {
        self.update_status(id, TaskStatus::Completed)
    }

    /// Mark a task as failed
    pub fn fail_task(&mut self, id: &str) -> Result<(), String> {
        self.update_status(id, TaskStatus::Failed)
    }

    /// Get all tasks
    pub fn all_tasks(&self) -> Vec<&Task> {
        self.tasks.values().collect()
    }

    /// Get pending tasks
    pub fn pending_tasks(&self) -> Vec<&Task> {
        self.tasks
            .values()
            .filter(|t| t.status == TaskStatus::Pending)
            .collect()
    }

    /// Get in-progress tasks
    pub fn in_progress_tasks(&self) -> Vec<&Task> {
        self.tasks
            .values()
            .filter(|t| t.status == TaskStatus::InProgress)
            .collect()
    }

    /// Get completed tasks
    pub fn completed_tasks(&self) -> Vec<&Task> {
        self.tasks
            .values()
            .filter(|t| t.status == TaskStatus::Completed)
            .collect()
    }

    /// Get tasks that are ready to start (not blocked and pending)
    pub fn ready_tasks(&self) -> Vec<&Task> {
        self.tasks
            .values()
            .filter(|t| t.can_start())
            .collect()
    }

    /// Remove a task
    pub fn remove_task(&mut self, id: &str) -> Option<Task> {
        self.tasks.remove(id)
    }

    /// Clear all tasks
    pub fn clear(&mut self) {
        self.tasks.clear();
    }

    /// Get task count
    pub fn count(&self) -> usize {
        self.tasks.len()
    }

    /// Generate a summary string
    pub fn summary(&self) -> String {
        let total = self.count();
        let completed = self.completed_tasks().len();
        let in_progress = self.in_progress_tasks().len();
        let pending = self.pending_tasks().len();
        let failed = self.tasks.values().filter(|t| t.status == TaskStatus::Failed).count();

        format!(
            "Tasks: {}/{} done, {} in progress, {} pending, {} failed",
            completed, total, in_progress, pending, failed
        )
    }
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_creation() {
        let task = Task::new("Implement feature X")
            .with_description("Add the new feature to the codebase")
            .with_active_form("Implementing feature X");

        assert_eq!(task.subject, "Implement feature X");
        assert_eq!(task.status, TaskStatus::Pending);
        assert_eq!(task.active_form, Some("Implementing feature X".to_string()));
    }

    #[test]
    fn test_task_manager() {
        let mut manager = TaskManager::new();

        let task1 = Task::new("Task 1");
        let task2 = Task::new("Task 2");

        let id1 = manager.add_task(task1);
        let id2 = manager.add_task(task2);

        assert_eq!(manager.count(), 2);
        assert_eq!(manager.pending_tasks().len(), 2);

        // Mark first task as in progress
        manager.start_task(&id1).unwrap();
        assert_eq!(manager.pending_tasks().len(), 1);
        assert_eq!(manager.in_progress_tasks().len(), 1);

        // Complete first task
        manager.complete_task(&id1).unwrap();
        assert_eq!(manager.completed_tasks().len(), 1);
        assert_eq!(manager.in_progress_tasks().len(), 0);
    }

    #[test]
    fn test_task_blocking() {
        let mut manager = TaskManager::new();

        let task1 = Task::new("Task 1");
        let task1_id = manager.add_task(task1);

        let task2 = Task::new("Task 2").blocked_by(&task1_id);
        let task2_id = manager.add_task(task2);

        let pending = manager.pending_tasks();
        assert_eq!(pending.len(), 1); // Only task1 is pending
        assert_eq!(pending[0].id, task1_id);

        // Verify task2 is blocked by task1
        assert!(task2.is_blocked());
    }

    #[test]
    fn test_task_status_display() {
        assert_eq!(TaskStatus::Pending.to_string(), "pending");
        assert_eq!(TaskStatus::InProgress.to_string(), "in_progress");
        assert_eq!(TaskStatus::Completed.to_string(), "completed");
        assert_eq!(TaskStatus::Failed.to_string(), "failed");
    }
}

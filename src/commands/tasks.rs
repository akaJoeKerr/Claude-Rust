//! Tasks command for task management
//!
//! Provides task tracking and management capabilities.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;

/// Tasks command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "tasks", about = "Manage tasks and todos")]
pub struct TasksCommand {
    /// Operation to perform
    #[clap(subcommand)]
    pub operation: TasksOperation,

    /// List all tasks
    #[clap(short, long)]
    pub list: bool,

    /// Add a new task
    #[clap(short, long)]
    pub add: Option<String>,

    /// Complete a task
    #[clap(short = 'C', long)]
    pub complete: Option<usize>,

    /// Delete a task
    #[clap(short = 'd', long)]
    pub delete: Option<usize>,

    /// Clear completed tasks
    #[clap(short = 'x', long)]
    pub clear: bool,

    /// Show detailed output
    #[clap(short = 'v', long)]
    pub verbose: bool,
}

impl TasksCommand {
    pub fn new() -> Self {
        Self {
            operation: TasksOperation::List,
            list: false,
            add: None,
            complete: None,
            delete: None,
            clear: false,
            verbose: false,
        }
    }
}

#[derive(clap::Subcommand, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TasksOperation {
    /// List all tasks
    List,
    /// Add a new task
    Add,
    /// Complete a task
    Complete,
    /// Delete a task
    Delete,
    /// Clear completed tasks
    Clear,
}

impl Default for TasksCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for TasksCommand {
    fn name(&self) -> &'static str {
        "tasks"
    }

    fn description(&self) -> &'static str {
        "Manage tasks and todo items"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        match self.operation {
            TasksOperation::List | TasksOperation::Clear => {
                self.list_tasks(ctx)
            }
            TasksOperation::Add => {
                if let Some(ref task) = self.add {
                    self.add_task(ctx, task)
                } else {
                    Err(CommandError::Validation("Task description required for add operation".to_string()))
                }
            }
            TasksOperation::Complete => {
                if let Some(id) = self.complete {
                    self.complete_task(ctx, id)
                } else {
                    Err(CommandError::Validation("Task ID required for complete operation".to_string()))
                }
            }
            TasksOperation::Delete => {
                if let Some(id) = self.delete {
                    self.delete_task(ctx, id)
                } else {
                    Err(CommandError::Validation("Task ID required for delete operation".to_string()))
                }
            }
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude tasks",
            "claude tasks add Test the new feature",
            "claude tasks complete 1",
            "claude tasks delete 2",
            "claude tasks clear",
        ]
    }
}

impl TasksCommand {
    fn list_tasks(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let tasks_file = ctx.workspace.join(".claude/tasks.json");

        if !tasks_file.exists() {
            return Ok(CommandResult::partial(
                "No tasks found",
                vec!["Use 'claude tasks add <task>' to create a task".to_string()],
            ));
        }

        let content = std::fs::read_to_string(&tasks_file)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read tasks: {}", e)))?;

        let tasks: TaskList = serde_json::from_str(&content)
            .unwrap_or_default();

        if self.operation == TasksOperation::Clear {
            let active_tasks = tasks.tasks.iter().filter(|t| !t.completed).count();
            let completed_count = tasks.tasks.iter().filter(|t| t.completed).count();

            return if completed_count > 0 {
                // Remove completed tasks
                let filtered_tasks: TaskList = TaskList {
                    tasks: tasks.tasks.into_iter().filter(|t| !t.completed).collect(),
                };

                let new_content = serde_json::to_string_pretty(&filtered_tasks)
                    .map_err(|e| CommandError::ExecutionFailed(format!("Failed to save tasks: {}", e)))?;

                std::fs::write(&tasks_file, new_content)
                    .map_err(|e| CommandError::ExecutionFailed(format!("Failed to write tasks: {}", e)))?;

                Ok(CommandResult::success_with_data(
                    format!("Cleared {} completed task(s)", completed_count),
                    serde_json::json!({
                        "cleared": completed_count,
                        "remaining": active_tasks,
                    }),
                ))
            } else {
                Ok(CommandResult::partial(
                    "No completed tasks to clear",
                    vec![format!("{} active task(s) remaining", active_tasks)],
                ))
            };
        }

        if tasks.tasks.is_empty() {
            return Ok(CommandResult::partial(
                "No tasks found",
                vec!["Use 'claude tasks add <task>' to create a task".to_string()],
            ));
        }

        let mut sections = Vec::new();
        sections.push("Tasks:".to_string());
        sections.push(String::new());

        let mut completed_count = 0;
        let mut active_count = 0;

        for task in &tasks.tasks {
            let status = if task.completed {
                completed_count += 1;
                "[✓]"
            } else {
                active_count += 1;
                "[ ]"
            };

            sections.push(format!("  {}. {}", status, task.description));

            if self.verbose {
                sections.push(format!("     Created: {}", task.created_at));
                sections.push(String::new());
            }
        }

        sections.push(String::new());
        sections.push(format!("Total: {} tasks ({} active, {} completed)",
            tasks.tasks.len(),
            active_count,
            completed_count
        ));

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn add_task(&self, ctx: &CommandContext, task: &str) -> Result<CommandResult, CommandError> {
        let tasks_file = ctx.workspace.join(".claude/tasks.json");

        let mut tasks: TaskList = if tasks_file.exists() {
            let content = std::fs::read_to_string(&tasks_file)
                .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read tasks: {}", e)))?;
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            TaskList::new()
        };

        let new_task_id = tasks.tasks.len() + 1;
        let new_task = Task {
            id: new_task_id,
            description: task.to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            completed: false,
        };

        tasks.tasks.push(new_task);

        self.save_tasks(&tasks_file, tasks)?;

        Ok(CommandResult::success_with_data(
            format!("Added task: {}", task),
            serde_json::json!({"task_id": new_task_id}),
        ))
    }

    fn complete_task(&self, ctx: &CommandContext, id: usize) -> Result<CommandResult, CommandError> {
        let tasks_file = ctx.workspace.join(".claude/tasks.json");

        let mut tasks: TaskList = serde_json::from_str(&tasks_file.to_string_lossy().to_string())
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read tasks: {}", e)))?;

        if id == 0 || id > tasks.tasks.len() {
            return Err(CommandError::Validation(format!("Invalid task ID: {}", id)));
        }

        let task = &mut tasks.tasks[id - 1];
        let task_description = task.description.clone();
        if task.completed {
            return Ok(CommandResult::partial(
                format!("Task {} is already completed", task_description),
                vec!["Use 'claude tasks list' to see all tasks".to_string()],
            ));
        }

        task.completed = true;

        self.save_tasks(&tasks_file, tasks)?;

        Ok(CommandResult::success_with_data(
            format!("Completed task: {}", task_description),
            serde_json::json!({"task_id": id}),
        ))
    }

    fn delete_task(&self, ctx: &CommandContext, id: usize) -> Result<CommandResult, CommandError> {
        let tasks_file = ctx.workspace.join(".claude/tasks.json");

        let mut tasks: TaskList = serde_json::from_str(&tasks_file.to_string_lossy().to_string())
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read tasks: {}", e)))?;

        if id == 0 || id > tasks.tasks.len() {
            return Err(CommandError::Validation(format!("Invalid task ID: {}", id)));
        }

        let removed = tasks.tasks.remove(id - 1);

        // Renumber remaining tasks
        for (i, task) in tasks.tasks.iter_mut().enumerate() {
            task.id = i + 1;
        }

        let remaining_count = tasks.tasks.len();
        self.save_tasks(&tasks_file, tasks)?;

        Ok(CommandResult::success_with_data(
            format!("Deleted task: {}", removed.description),
            serde_json::json!({"remaining": remaining_count}),
        ))
    }

    fn save_tasks(&self, tasks_file: &Path, tasks: TaskList) -> Result<(), CommandError> {
        if let Some(parent) = tasks_file.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let content = serde_json::to_string_pretty(&tasks)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to serialize tasks: {}", e)))?;

        std::fs::write(tasks_file, content)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to write tasks: {}", e)))?;

        Ok(())
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct TaskList {
    tasks: Vec<Task>,
}

impl TaskList {
    pub fn new() -> Self {
        Self { tasks: Vec::new() }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Task {
    id: usize,
    description: String,
    created_at: String,
    completed: bool,
}

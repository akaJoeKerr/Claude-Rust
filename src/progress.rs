//! Tool progress tracking system

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Tool execution progress state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolProgressState {
    /// Tool execution started
    Started,
    /// Tool is executing
    Running,
    /// Tool completed successfully
    Completed,
    /// Tool execution failed
    Failed,
    /// Tool execution cancelled
    Cancelled,
}

/// Base tool progress data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolProgressData {
    pub tool_name: String,
    pub tool_id: String,
    pub state: ToolProgressState,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub progress_percent: Option<u8>,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
}

impl ToolProgressData {
    pub fn new(tool_name: String) -> Self {
        let now = Utc::now();
        Self {
            tool_name,
            tool_id: Uuid::new_v4().to_string(),
            state: ToolProgressState::Started,
            started_at: now,
            updated_at: now,
            progress_percent: None,
            status_message: None,
            error_message: None,
        }
    }

    pub fn set_state(&mut self, state: ToolProgressState) {
        self.state = state;
        self.updated_at = Utc::now();
    }

    pub fn set_progress(&mut self, percent: u8) {
        self.progress_percent = Some(percent.min(100));
        self.updated_at = Utc::now();
    }

    pub fn set_status(&mut self, message: String) {
        self.status_message = Some(message);
        self.updated_at = Utc::now();
    }

    pub fn set_error(&mut self, error: String) {
        self.error_message = Some(error);
        self.state = ToolProgressState::Failed;
        self.updated_at = Utc::now();
    }

    pub fn is_complete(&self) -> bool {
        matches!(self.state, ToolProgressState::Completed | ToolProgressState::Failed | ToolProgressState::Cancelled)
    }
}

/// Bash tool specific progress
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BashProgress {
    pub base: ToolProgressData,
    pub command: String,
    pub exit_code: Option<i32>,
    pub stdout_lines: u32,
    pub stderr_lines: u32,
}

impl BashProgress {
    pub fn new(command: String) -> Self {
        Self {
            base: ToolProgressData::new("bash".to_string()),
            command,
            exit_code: None,
            stdout_lines: 0,
            stderr_lines: 0,
        }
    }
}

/// File edit tool specific progress
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEditProgress {
    pub base: ToolProgressData,
    pub file_path: String,
    pub lines_added: u32,
    pub lines_removed: u32,
    pub bytes_processed: u64,
}

impl FileEditProgress {
    pub fn new(file_path: String) -> Self {
        Self {
            base: ToolProgressData::new("file_edit".to_string()),
            file_path,
            lines_added: 0,
            lines_removed: 0,
            bytes_processed: 0,
        }
    }
}

/// Progress manager for tracking tool executions
pub struct ProgressManager {
    active_tools: Arc<Mutex<HashMap<String, ToolProgressData>>>,
    completed_tools: Arc<Mutex<Vec<ToolProgressData>>>,
    max_completed_history: usize,
}

impl ProgressManager {
    pub fn new(max_completed_history: usize) -> Self {
        Self {
            active_tools: Arc::new(Mutex::new(HashMap::new())),
            completed_tools: Arc::new(Mutex::new(Vec::new())),
            max_completed_history,
        }
    }

    /// Start tracking a new tool execution
    pub fn start_tool(&self, tool_name: String) -> String {
        let progress = ToolProgressData::new(tool_name.clone());
        let tool_id = progress.tool_id.clone();

        let mut active = self.active_tools.lock().unwrap();
        active.insert(tool_id.clone(), progress.clone());

        tracing::debug!("Started tool: {} (id: {})", tool_name, tool_id);
        tool_id
    }

    /// Update progress state
    pub fn update_state(&self, tool_id: &str, state: ToolProgressState) {
        let mut active = self.active_tools.lock().unwrap();
        if let Some(progress) = active.get_mut(tool_id) {
            progress.set_state(state);

            if progress.is_complete() {
                // Remove from active and add to completed
                let completed = active.remove(tool_id).unwrap();
                drop(active);

                let mut completed_list = self.completed_tools.lock().unwrap();
                completed_list.push(completed);
                if completed_list.len() > self.max_completed_history {
                    completed_list.remove(0);
                }
            }
        }
    }

    /// Update progress percentage
    pub fn update_progress(&self, tool_id: &str, percent: u8) {
        let mut active = self.active_tools.lock().unwrap();
        if let Some(progress) = active.get_mut(tool_id) {
            progress.set_progress(percent);
        }
    }

    /// Update status message
    pub fn update_status(&self, tool_id: &str, message: String) {
        let mut active = self.active_tools.lock().unwrap();
        if let Some(progress) = active.get_mut(tool_id) {
            progress.set_status(message);
        }
    }

    /// Mark tool as failed with error
    pub fn mark_failed(&self, tool_id: &str, error: String) {
        let mut active = self.active_tools.lock().unwrap();
        if let Some(progress) = active.get_mut(tool_id) {
            progress.set_error(error);

            // Move to completed
            let completed = active.remove(tool_id).unwrap();
            drop(active);

            let mut completed_list = self.completed_tools.lock().unwrap();
            completed_list.push(completed);
            if completed_list.len() > self.max_completed_history {
                completed_list.remove(0);
            }
        }
    }

    /// Get active tool progress
    pub fn get_active_progress(&self, tool_id: &str) -> Option<ToolProgressData> {
        let active = self.active_tools.lock().unwrap();
        active.get(tool_id).cloned()
    }

    /// Get all active tools
    pub fn get_all_active(&self) -> Vec<ToolProgressData> {
        let active = self.active_tools.lock().unwrap();
        active.values().cloned().collect()
    }

    /// Get completed tools history
    pub fn get_completed(&self) -> Vec<ToolProgressData> {
        let completed = self.completed_tools.lock().unwrap();
        completed.clone()
    }

    /// Get last N completed tools
    pub fn get_last_completed(&self, n: usize) -> Vec<ToolProgressData> {
        let completed = self.completed_tools.lock().unwrap();
        let len = completed.len();
        completed.get(len.saturating_sub(n)..len)
            .unwrap_or(&[])
            .to_vec()
    }

    /// Cancel a running tool
    pub fn cancel_tool(&self, tool_id: &str) {
        tracing::debug!("Cancelling tool: {}", tool_id);
        self.update_state(tool_id, ToolProgressState::Cancelled);
    }

    /// Clear completed history
    pub fn clear_completed(&self) {
        let mut completed = self.completed_tools.lock().unwrap();
        completed.clear();
    }

    /// Get summary of active tools
    pub fn get_active_summary(&self) -> String {
        let active = self.get_all_active();
        if active.is_empty() {
            "No active tools".to_string()
        } else {
            let tools: Vec<String> = active
                .iter()
                .map(|p| {
                    let status = match p.state {
                        ToolProgressState::Started => "🔵",
                        ToolProgressState::Running => "🟢",
                        _ => "⚫",
                    };
                    let progress = p.progress_percent.map(|p| format!(" {}%", p)).unwrap_or_default();
                    format!("{}{}{}{} ", status, p.tool_name, progress, if p.status_message.is_some() { "" } else { "" })
                })
                .collect();
            format!("Active: {}", tools.join(", "))
        }
    }

    /// Get recent activity summary
    pub fn get_activity_summary(&self, limit: usize) -> String {
        let completed = self.get_last_completed(limit);
        if completed.is_empty() {
            "No recent activity".to_string()
        } else {
            let status_icons = std::collections::HashMap::from([
                (ToolProgressState::Completed, "✅"),
                (ToolProgressState::Failed, "❌"),
                (ToolProgressState::Cancelled, "⏹️"),
            ]);

            let tools: Vec<String> = completed
                .iter()
                .rev()
                .map(|p| {
                    let icon = *status_icons.get(&p.state).unwrap_or(&"⚫");
                    let duration = (p.updated_at - p.started_at).num_seconds();
                    format!("{} {} ({}s)", icon, p.tool_name, duration)
                })
                .collect();
            tools.join("\n")
        }
    }
}

impl Default for ProgressManager {
    fn default() -> Self {
        Self::new(50)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_progress_tracking() {
        let manager = ProgressManager::new(10);

        let tool_id = manager.start_tool("bash".to_string());
        assert_eq!(manager.get_all_active().len(), 1);

        manager.update_progress(&tool_id, 50);
        let progress = manager.get_active_progress(&tool_id).unwrap();
        assert_eq!(progress.progress_percent, Some(50));

        manager.update_state(&tool_id, ToolProgressState::Completed);
        assert_eq!(manager.get_all_active().len(), 0);
        assert_eq!(manager.get_completed().len(), 1);
    }

    #[test]
    fn test_tool_failure() {
        let manager = ProgressManager::new(10);

        let tool_id = manager.start_tool("file_read".to_string());
        manager.mark_failed(&tool_id, "File not found".to_string());

        assert_eq!(manager.get_all_active().len(), 0);
        let completed = manager.get_completed().first().unwrap();
        assert_eq!(completed.state, ToolProgressState::Failed);
        assert_eq!(completed.error_message, Some("File not found".to_string()));
    }
}

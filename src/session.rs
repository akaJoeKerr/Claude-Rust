//! Session persistence and management

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use chrono::{DateTime, Utc};
use anyhow::{Context, Result};

const MAX_SESSIONS: usize = 50;

/// Session metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMetadata {
    pub id: String,
    pub started_at: DateTime<Utc>,
    pub last_active: DateTime<Utc>,
    pub project_path: String,
    pub message_count: usize,
    pub tool_executions: usize,
    pub total_duration_ms: u64,
}

impl SessionMetadata {
    pub fn new(project_path: String) -> Self {
        let now = Utc::now();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            started_at: now,
            last_active: now,
            project_path,
            message_count: 0,
            tool_executions: 0,
            total_duration_ms: 0,
        }
    }

    pub fn update_activity(&mut self) {
        self.last_active = Utc::now();
    }

    pub fn increment_message_count(&mut self) {
        self.message_count += 1;
        self.update_activity();
    }

    pub fn increment_tool_count(&mut self) {
        self.tool_executions += 1;
        self.update_activity();
    }

    pub fn add_duration(&mut self, ms: u64) {
        self.total_duration_ms += ms;
    }

    pub fn duration_seconds(&self) -> f64 {
        (self.last_active - self.started_at).num_seconds() as f64
    }
}

/// Session data with messages
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionData {
    pub metadata: SessionMetadata,
    pub messages: Vec<SessionMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMessage {
    pub role: String,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub tool_calls: Vec<String>,
}

impl SessionMessage {
    pub fn new(role: String, content: String, tool_calls: Vec<String>) -> Self {
        Self {
            role,
            content,
            timestamp: Utc::now(),
            tool_calls,
        }
    }
}

/// Session manager
pub struct SessionManager {
    current_session: Option<SessionData>,
    sessions_dir: PathBuf,
    current_session_file: PathBuf,
}

impl SessionManager {
    pub fn new(sessions_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&sessions_dir)?;

        let current_session_file = sessions_dir.join("current_session.json");

        Ok(Self {
            current_session: None,
            sessions_dir,
            current_session_file,
        })
    }

    pub fn start_session(&mut self, project_path: String) -> Result<String> {
        let session_data = SessionData {
            metadata: SessionMetadata::new(project_path),
            messages: Vec::new(),
        };

        let session_id = session_data.metadata.id.clone();
        self.current_session = Some(session_data);

        self.save_current_session()?;
        tracing::info!("Started new session: {}", session_id);

        Ok(session_id)
    }

    pub fn current_session_id(&self) -> Option<&str> {
        self.current_session.as_ref().map(|s| s.metadata.id.as_str())
    }

    pub fn resume_session(&mut self, session_id: String) -> Result<SessionData> {
        let session_file = self.sessions_dir.join(format!("{}.json", session_id));

        if !session_file.exists() {
            return Err(anyhow::anyhow!("Session not found: {}", session_id));
        }

        let file = File::open(&session_file)?;
        let reader = BufReader::new(file);
        let session_data: SessionData = serde_json::from_reader(reader)?;

        self.current_session = Some(session_data.clone());
        self.save_current_session()?;

        tracing::info!("Resumed session: {}", session_id);
        Ok(session_data)
    }

    pub fn add_message(&mut self, role: String, content: String, tool_calls: Vec<String>) {
        if let Some(session) = &mut self.current_session {
            session.messages.push(SessionMessage::new(role.clone(), content, tool_calls));
            session.metadata.increment_message_count();
        }
    }

    pub fn get_messages(&self) -> Vec<SessionMessage> {
        if let Some(session) = &self.current_session {
            session.messages.clone()
        } else {
            Vec::new()
        }
    }

    pub fn get_metadata(&self) -> Option<SessionMetadata> {
        self.current_session.as_ref().map(|s| s.metadata.clone())
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionMetadata>> {
        let mut sessions = Vec::new();

        for entry in fs::read_dir(&self.sessions_dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.extension() == Some(std::ffi::OsStr::new("json"))
                && path.file_name() != Some(std::ffi::OsStr::new("current_session.json"))
            {
                if let Ok(metadata) = self.load_session_metadata(&path) {
                    sessions.push(metadata);
                }
            }
        }

        sessions.sort_by(|a, b| b.last_active.cmp(&a.last_active));
        sessions.truncate(MAX_SESSIONS);

        Ok(sessions)
    }

    fn load_session_metadata(&self, path: &Path) -> Result<SessionMetadata> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let session: SessionData = serde_json::from_reader(reader)?;
        Ok(session.metadata)
    }

    pub fn save_current_session(&self) -> Result<()> {
        if let Some(session) = &self.current_session {
            let session_file = self.sessions_dir.join(format!("{}.json", session.metadata.id));

            let file = File::create(&session_file)?;
            let writer = BufWriter::new(file);
            serde_json::to_writer_pretty(writer, session)?;

            let pointer_file = File::create(&self.current_session_file)?;
            serde_json::to_writer_pretty(pointer_file, &session.metadata.id)?;
        }
        Ok(())
    }

    pub fn export_session(&self, session_id: Option<String>, output_path: &Path) -> Result<()> {
        let session_data = if let Some(id) = session_id {
            let file = self.sessions_dir.join(format!("{}.json", id));
            let reader = BufReader::new(File::open(file)?);
            serde_json::from_reader(reader)?
        } else if let Some(ref session) = self.current_session {
            session.clone()
        } else {
            return Err(anyhow::anyhow!("No session to export"));
        };

        let export_data = serde_json::to_string_pretty(&session_data)?;
        fs::write(output_path, export_data)?;

        Ok(())
    }

    pub fn delete_session(&mut self, session_id: String) -> Result<bool> {
        let session_file = self.sessions_dir.join(format!("{}.json", session_id));

        if session_file.exists() {
            fs::remove_file(session_file)?;

            if let Some(ref session) = self.current_session {
                if session.metadata.id == session_id {
                    self.current_session = None;
                    if self.current_session_file.exists() {
                        fs::remove_file(&self.current_session_file)?;
                    }
                }
            }
            return Ok(true);
        }

        Ok(false)
    }

    pub fn cleanup_old_sessions(&self, days_old: u64) -> Result<usize> {
        let cutoff = Utc::now() - chrono::Duration::days(days_old as i64);
        let mut removed = 0;

        for entry in fs::read_dir(&self.sessions_dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.extension() == Some(std::ffi::OsStr::new("json"))
                && path.file_name() != Some(std::ffi::OsStr::new("current_session.json"))
            {
                if let Ok(metadata) = self.load_session_metadata(&path) {
                    if metadata.last_active < cutoff {
                        fs::remove_file(&path)?;
                        removed += 1;
                    }
                }
            }
        }

        tracing::info!("Cleaned up {} old sessions", removed);
        Ok(removed)
    }

    pub fn get_statistics(&self) -> Result<SessionStatistics> {
        let sessions = self.list_sessions()?;
        let total_messages: usize = sessions.iter().map(|s| s.message_count).sum();
        let total_tools: usize = sessions.iter().map(|s| s.tool_executions).sum();
        let total_duration: u64 = sessions.iter().map(|s| s.total_duration_ms).sum();

        Ok(SessionStatistics {
            total_sessions: sessions.len(),
            total_messages,
            total_tools,
            total_duration_ms: total_duration,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStatistics {
    pub total_sessions: usize,
    pub total_messages: usize,
    pub total_tools: usize,
    pub total_duration_ms: u64,
}

impl SessionStatistics {
    pub fn total_duration_seconds(&self) -> f64 {
        self.total_duration_ms as f64 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_creation() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(temp_dir.path().to_path_buf()).unwrap();

        let session_id = manager.start_session("/test/project".to_string()).unwrap();
        assert!(session_id.len() > 0);

        assert_eq!(manager.current_session_id(), Some(session_id.as_str()));
    }

    #[test]
    fn test_session_messages() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(temp_dir.path().to_path_buf()).unwrap();

        manager.start_session("/test/project".to_string()).unwrap();
        manager.add_message("user".to_string(), "test message".to_string(), vec![]);

        let messages = manager.get_messages();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].role, "user");
    }

    #[test]
    fn test_session_persistence() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(temp_dir.path().to_path_buf()).unwrap();

        let session_id = manager.start_session("/test/project".to_string()).unwrap();
        manager.add_message("user".to_string(), "test message".to_string(), vec![]);

        let mut new_manager = SessionManager::new(temp_dir.path().to_path_buf()).unwrap();
        let session = new_manager.resume_session(session_id).unwrap();

        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.messages[0].content, "test message");
    }
}

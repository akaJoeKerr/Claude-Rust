//! Command history system with paste content support

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::sync::{Arc, Mutex};
use chrono::{DateTime, Utc};
use anyhow::{Context, Result};

const MAX_HISTORY_ITEMS: usize = 100;
const MAX_INLINE_PASTE_LENGTH: usize = 1024;

/// Pasted content (text or image)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PastedContent {
    pub id: u32,
    #[serde(rename = "type")]
    pub content_type: String, // "text" or "image"
    pub content: Option<String>, // Inline content for small pastes
    pub content_hash: Option<String>, // Hash reference for large pastes
    pub media_type: Option<String>,
    pub filename: Option<String>,
}

impl PastedContent {
    pub fn new(id: u32, content_type: &str) -> Self {
        Self {
            id,
            content_type: content_type.to_string(),
            content: None,
            content_hash: None,
            media_type: None,
            filename: None,
        }
    }

    pub fn with_content(mut self, content: String) -> Self {
        if content.len() <= MAX_INLINE_PASTE_LENGTH {
            self.content = Some(content);
        } else {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            content.hash(&mut hasher);
            self.content_hash = Some(format!("{:x}", hasher.finish()));
            // Store large content in paste store when added to history
            self.content = Some(content); // Temporarily store for processing
        }
        self
    }
}

/// History entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub display: String,
    pub pasted_contents: HashMap<u32, PastedContent>,
    pub timestamp: i64,
    pub project: String,
    pub session_id: Option<String>,
}

impl HistoryEntry {
    pub fn new(display: String, project: String, session_id: Option<String>) -> Self {
        Self {
            display,
            pasted_contents: HashMap::new(),
            timestamp: Utc::now().timestamp_millis(),
            project,
            session_id,
        }
    }

    pub fn add_paste_content(&mut self, content: PastedContent) {
        self.pasted_contents.insert(content.id, content);
    }

    /// Format pasted text reference
    pub fn format_pasted_text_ref(id: u32, num_lines: usize) -> String {
        if num_lines == 0 {
            format!("[Pasted text #{}]", id)
        } else {
            format!("[Pasted text #{} +{} lines]", id, num_lines)
        }
    }

    /// Format image reference
    pub fn format_image_ref(id: u32) -> String {
        format!("[Image #{}]", id)
    }

    /// Get formatted display text with paste references
    pub fn get_formatted_display(&self) -> String {
        let mut result = self.display.clone();

        // Add paste references
        if !self.pasted_contents.is_empty() {
            for (id, content) in &self.pasted_contents {
                match content.content_type.as_str() {
                    "text" => {
                        if let Some(text) = &content.content {
                            let lines = text.lines().count() - 1;
                            result.push(' ');
                            result.push_str(&Self::format_pasted_text_ref(*id, lines));
                        }
                    }
                    "image" => {
                        result.push(' ');
                        result.push_str(&Self::format_image_ref(*id));
                    }
                    _ => {}
                }
            }
        }

        result
    }
}

/// Command history manager
pub struct HistoryManager {
    entries: Arc<Mutex<Vec<HistoryEntry>>>,
    history_file: PathBuf,
    paste_store_dir: PathBuf,
    project_path: PathBuf,
    session_id: String,
}

impl HistoryManager {
    pub fn new(
        project_path: PathBuf,
        history_dir: PathBuf,
        session_id: String,
    ) -> Result<Self> {
        // Ensure directories exist
        std::fs::create_dir_all(&history_dir)?;
        let paste_store_dir = history_dir.join("paste_store");
        std::fs::create_dir_all(&paste_store_dir)?;

        let history_file = history_dir.join("commands.jsonl");

        Ok(Self {
            entries: Arc::new(Mutex::new(Vec::new())),
            history_file,
            paste_store_dir,
            project_path: project_path.canonicalize()
                .unwrap_or_else(|_| project_path.clone()),
            session_id,
        })
    }

    /// Add entry to history
    pub fn add(&self, entry: &HistoryEntry) -> Result<()> {
        let mut entries = self.entries.lock().unwrap();

        // Add to in-memory entries
        if entries.len() >= MAX_HISTORY_ITEMS {
            entries.remove(0);
        }
        entries.push(entry.clone());

        // Store large pasted content in paste store
        for (id, content) in &entry.pasted_contents {
            if let (Some(hash), Some(text)) = (&content.content_hash, &content.content) {
                if text.len() > MAX_INLINE_PASTE_LENGTH {
                    self.store_paste_content(hash, text)?;
                }
            }
        }

        // Write to history file (atomic append)
        self.append_to_file(entry)?;

        Ok(())
    }

    /// Store large paste content in paste store
    fn store_paste_content(&self, hash: &str, content: &str) -> Result<()> {
        let file_path = self.paste_store_dir.join(format!("{}.txt", hash));
        if !file_path.exists() {
            let mut file = File::create(file_path)?;
            write!(file, "{}", content)?;
        }
        Ok(())
    }

    /// Append entry to history file
    fn append_to_file(&self, entry: &HistoryEntry) -> Result<()> {
        let serialized = serde_json::to_string(entry)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.history_file)?;

        writeln!(file, "{}", serialized)?;

        Ok(())
    }

    /// Load history from file
    pub fn load(&self) -> Result<()> {
        if !self.history_file.exists() {
            return Ok(());
        }

        let file = File::open(&self.history_file)?;
        let reader = BufReader::new(file);
        let mut entries = self.entries.lock().unwrap();

        entries.clear();

        for line in reader.lines() {
            let line = line?;
            if let Ok(entry) = serde_json::from_str::<HistoryEntry>(&line) {
                // Only load entries for current project
                if entry.project == self.project_path.to_string_lossy().to_string() {
                    entries.push(entry.clone());
                    if entries.len() >= MAX_HISTORY_ITEMS {
                        break;
                    }
                }
            }
        }

        Ok(())
    }

    /// Get history entries
    pub fn get_entries(&self) -> Vec<HistoryEntry> {
        let entries = self.entries.lock().unwrap();
        entries.clone()
    }

    /// Get last N entries
    pub fn get_last_entries(&self, n: usize) -> Vec<HistoryEntry> {
        let entries = self.entries.lock().unwrap();
        let len = entries.len();
        entries.get(len.saturating_sub(n)..len)
            .unwrap_or(&[])
            .to_vec()
    }

    /// Clear all history
    pub fn clear(&self) -> Result<()> {
        let mut entries = self.entries.lock().unwrap();
        entries.clear();

        // Remove history file
        if self.history_file.exists() {
            std::fs::remove_file(&self.history_file)?;
        }

        // Clear paste store
        if self.paste_store_dir.exists() {
            for entry in std::fs::read_dir(&self.paste_store_dir)? {
                let entry = entry?;
                std::fs::remove_file(entry.path())?;
            }
        }

        Ok(())
    }

    /// Remove last entry (for undo functionality)
    pub fn remove_last(&self) -> Result<()> {
        let mut entries = self.entries.lock().unwrap();
        if !entries.is_empty() {
            entries.pop();
        }
        Ok(())
    }

    /// Count paste text lines
    pub fn count_paste_lines(text: &str) -> usize {
        text.lines().count().saturating_sub(1)
    }

    /// Search history by pattern
    pub fn search(&self, pattern: &str) -> Vec<HistoryEntry> {
        let entries = self.entries.lock().unwrap();
        let pattern_lower = pattern.to_lowercase();

        entries
            .iter()
            .filter(|entry| {
                entry.display.to_lowercase().contains(&pattern_lower)
            })
            .cloned()
            .collect()
    }

    /// Export history to file
    pub fn export(&self, path: &Path) -> Result<()> {
        let entries = self.entries.lock().unwrap();
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);

        writeln!(writer, "# Joker Command History")?;
        writeln!(writer, "# Project: {}", self.project_path.display())?;
        writeln!(writer, "# Session: {}", self.session_id)?;
        writeln!(writer, "# Total entries: {}", entries.len())?;
        writeln!(writer, "# Generated: {}", Utc::now().to_rfc3339())?;
        writeln!(writer, "{}", "-".repeat(60))?;

        for entry in entries.iter() {
            writeln!(writer, "\n[{}]", entry.display)?;
            writeln!(writer, "  Timestamp: {}", DateTime::from_timestamp(entry.timestamp / 1000, 0).unwrap_or_default().to_rfc3339())?;
        }

        writer.flush()?;

        Ok(())
    }

    /// Get formatted history for display
    pub fn get_formatted_history(&self, limit: usize) -> Vec<String> {
        let entries = self.entries.lock().unwrap();
        entries
            .iter()
            .rev()
            .take(limit)
            .map(|entry| entry.get_formatted_display())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_history_entry_creation() {
        let entry = HistoryEntry::new(
            "test command".to_string(),
            "/tmp/project".to_string(),
            Some("test-session".to_string()),
        );

        assert_eq!(entry.display, "test command");
        assert!(entry.timestamp > 0);
    }

    #[test]
    fn test_paste_ref_formatting() {
        assert_eq!(
            HistoryEntry::format_pasted_text_ref(1, 0),
            "[Pasted text #1]"
        );
        assert_eq!(
            HistoryEntry::format_pasted_text_ref(1, 10),
            "[Pasted text #1 +10 lines]"
        );
        assert_eq!(
            HistoryEntry::format_image_ref(1),
            "[Image #1]"
        );
    }

    #[test]
    fn test_count_lines() {
        assert_eq!(HistoryManager::count_paste_lines(""), 0);
        assert_eq!(HistoryManager::count_paste_lines("single line"), 0);
        assert_eq!(HistoryManager::count_paste_lines("line1\nline2"), 1);
        assert_eq!(HistoryManager::count_paste_lines("line1\nline2\nline3"), 2);
    }
}

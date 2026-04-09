//! File read/write/edit tools

use crate::types::{Tool, ToolContext, ToolInput, ToolOutput, ToolResult};
use crate::types::PermissionMode;
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::json;
use std::path::{Path, PathBuf};

/// File read tool
pub struct FileReadTool {
    max_file_size_bytes: u64,
}

impl FileReadTool {
    pub fn new() -> Self {
        Self {
            max_file_size_bytes: 10 * 1024 * 1024, // 10MB
        }
    }

    pub fn with_max_size(mut self, max_bytes: u64) -> Self {
        self.max_file_size_bytes = max_bytes;
        self
    }

    fn resolve_path(&self, path: &str, ctx: &ToolContext) -> PathBuf {
        let p = PathBuf::from(path);
        if p.is_absolute() {
            p
        } else {
            ctx.cwd.join(path)
        }
    }
}

impl Default for FileReadTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for FileReadTool {
    fn name(&self) -> &'static str {
        "file_read"
    }

    fn description(&self) -> &'static str {
        "Read the complete contents of a file. Returns the file's contents as a string."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to read"
                }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let path_str = input
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'path' field".to_string());

        match path_str {
            Ok(path) => {
                let full_path = self.resolve_path(path, ctx);

                // Check file size
                if let Ok(metadata) = tokio::fs::metadata(&full_path).await {
                    if metadata.len() > self.max_file_size_bytes {
                        return ToolResult::Error(format!(
                            "File too large ({} bytes, max {} bytes)",
                            metadata.len(),
                            self.max_file_size_bytes
                        ));
                    }
                }

                match tokio::fs::read_to_string(&full_path).await {
                    Ok(contents) => {
                        ToolResult::Success(json!({
                            "path": full_path.display().to_string(),
                            "contents": contents,
                            "size": contents.len()
                        }))
                    }
                    Err(e) => {
                        ToolResult::Error(format!("Failed to read file: {} - {}", path, e))
                    }
                }
            }
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        true
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    fn get_path(&self, input: &ToolInput) -> Option<String> {
        input.get("path").and_then(|v| v.as_str()).map(|s| s.to_string())
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("open cat view inspect")
    }
}

/// File write tool
pub struct FileWriteTool;

impl FileWriteTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for FileWriteTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for FileWriteTool {
    fn name(&self) -> &'static str {
        "file_write"
    }

    fn description(&self) -> &'static str {
        "Write content to a file, overwriting any existing content. Use this sparingly."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to write the file"
                },
                "contents": {
                    "type": "string",
                    "description": "Content to write to the file"
                }
            },
            "required": ["path", "contents"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let path_str = input
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'path' field".to_string());

        let contents = input
            .get("contents")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'contents' field".to_string());

        match (path_str, contents) {
            (Ok(path), Ok(content)) => {
                let full_path = if PathBuf::from(path).is_absolute() {
                    PathBuf::from(path)
                } else {
                    ctx.cwd.join(path)
                };

                // Ensure parent directory exists
                if let Some(parent) = full_path.parent() {
                    if !parent.exists() {
                        if let Err(e) = tokio::fs::create_dir_all(parent).await {
                            return ToolResult::Error(format!(
                                "Failed to create directory: {}",
                                e
                            ));
                        }
                    }
                }

                match tokio::fs::write(&full_path, content).await {
                    Ok(_) => ToolResult::Success(json!({
                        "path": full_path.display().to_string(),
                        "success": true
                    })),
                    Err(e) => ToolResult::Error(format!("Failed to write file: {}", e)),
                }
            }
            (path_err, _) if path_err.is_err() => ToolResult::Error("Missing 'path' field".to_string()),
            (_, content_err) => ToolResult::Error("Missing 'contents' field".to_string()),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        false
    }

    fn is_destructive(&self, _input: &ToolInput) -> bool {
        true // Overwrites existing content
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        true
    }

    fn get_path(&self, input: &ToolInput) -> Option<String> {
        input.get("path").and_then(|v| v.as_str()).map(|s| s.to_string())
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("save create overwrite")
    }
}

/// File edit tool (diff-based editing)
pub struct FileEditTool {
    max_file_size_bytes: u64,
    enable_preview: bool,
    enable_undo: bool,
}

impl FileEditTool {
    pub fn new() -> Self {
        Self {
            max_file_size_bytes: 10 * 1024 * 1024,
            enable_preview: true,
            enable_undo: true,
        }
    }

    pub fn with_max_size(mut self, max_bytes: u64) -> Self {
        self.max_file_size_bytes = max_bytes;
        self
    }

    pub fn with_preview(mut self, enable: bool) -> Self {
        self.enable_preview = enable;
        self
    }

    pub fn with_undo(mut self, enable: bool) -> Self {
        self.enable_undo = enable;
        self
    }
    
    /// Apply SED-style replacement to content
    fn apply_sed_replacement(&self, content: &str, pattern: &str, replacement: &str) -> Result<String> {
        // Parse SED pattern/flags
        let parts: Vec<&str> = pattern.split('/').collect();
        if parts.len() < 2 {
            return Ok(content.to_string()); // No change
        }
        
        let search_pattern = parts[1].replace(".*", ".*").replace(".", ".");
        let replace_text = replacement;
        let flags = if parts.len() > 2 {
            parts[2]
        } else {
            ""
        };
        
        let global = flags.contains('g');
        let case_insensitive = flags.contains('i');
        let multiline = flags.contains('m');
        
        // Build regex with appropriate flags
        let mut builder = regex::RegexBuilder::new(&search_pattern);
        if case_insensitive {
            builder.case_insensitive(true);
        }
        if multiline {
            builder.multi_line(true);
        }
        
        let re = builder.build()
            .context(format!("Invalid regex pattern: {}", search_pattern))?;
        
        if global {
            Ok(re.replace_all(content, replace_text).to_string())
        } else {
            Ok(re.replace(content, replace_text).to_string())
        }
    }
    
    /// Generate a diff preview
    fn generate_diff(&self, original: &str, modified: &str) -> DiffPreview {
        let original_lines: Vec<&str> = original.lines().collect();
        let modified_lines: Vec<&str> = modified.lines().collect();
        
        let mut hunks = Vec::new();
        let mut i = 0;
        let mut j = 0;
        
        while i < original_lines.len() || j < modified_lines.len() {
            let mut hunk_start = (i + 1, j + 1);
            let mut original_block = Vec::new();
            let mut modified_block = Vec::new();
            
            // Find changes
            while i < original_lines.len() && j < modified_lines.len() && original_lines[i] == modified_lines[j] {
                i += 1;
                j += 1;
            }
            
            if i >= original_lines.len() && j >= modified_lines.len() {
                break;
            }
            
            // Collect changed lines
            let mut context_before = 3;
            while i < original_lines.len() && j < modified_lines.len() && original_lines[i] == modified_lines[j] {
                if context_before > 0 {
                    original_block.push((" ".to_string(), original_lines[i].to_string()));
                    modified_block.push((" ".to_string(), modified_lines[j].to_string()));
                    i += 1;
                    j += 1;
                    context_before -= 1;
                } else {
                    break;
                }
            }
            
            // Collect deletions
            while i < original_lines.len() && (j >= modified_lines.len() || original_lines[i] != modified_lines[j]) {
                original_block.push(("-".to_string(), original_lines[i].to_string()));
                i += 1;
            }
            
            // Collect additions
            while j < modified_lines.len() && (i >= original_lines.len() || original_lines[i] != modified_lines[j]) {
                modified_block.push(("+".to_string(), modified_lines[j].to_string()));
                j += 1;
            }
            
            if !original_block.is_empty() || !modified_block.is_empty() {
                hunks.push(DiffHunk {
                    file_line_start: hunk_start.0,
                    file_line_end: i,
                    original: original_block,
                    modified: modified_block,
                });
            }
        }
        
        DiffPreview {
            changes_count: hunks.len(),
            hunks,
        }
    }
    
    /// Generate undo command
    fn generate_undo_command(&self, path: &str) -> String {
        format!("git checkout -- \"{}\"", path)
    }
}

impl Default for FileEditTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for FileEditTool {
    fn name(&self) -> &'static str {
        "file_edit"
    }

    fn description(&self) -> &'static str {
        "Edit a file by providing exact old text and replacement text. Safer than file_write for partial edits."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file"
                },
                "old_text": {
                    "type": "string",
                    "description": "Exact text to replace (for exact match mode)"
                },
                "new_text": {
                    "type": "string",
                    "description": "Text to replace with"
                },
                "sed_pattern": {
                    "type": "string",
                    "description": "SED-style pattern (e.g., s/foo/bar/gi) as alternative to old_text"
                },
                "preview": {
                    "type": "boolean",
                    "description": "Generate diff preview without applying changes",
                    "default": false
                },
                "verify_after": {
                    "type": "boolean",
                    "description": "Verify the file after edit",
                    "default": true
                }
            },
            "required": ["path", "new_text"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let path_str = input
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'path' field".to_string());

        let new_text = input
            .get("new_text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'new_text' field".to_string());

        let old_text = input.get("old_text").and_then(|v| v.as_str());
        let sed_pattern = input.get("sed_pattern").and_then(|v| v.as_str());
        let preview_only = input.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
        let verify_after = input.get("verify_after").and_then(|v| v.as_bool()).unwrap_or(true);

        match (path_str, new_text) {
            (Ok(path), Ok(new)) => {
                let full_path = ctx.cwd.join(path);

                // Read current content
                let current_content = match tokio::fs::read_to_string(&full_path).await {
                    Ok(c) => c,
                    Err(e) => {
                        return ToolResult::Error(format!("Failed to read file: {}", e))
                    }
                };

                // Apply edit based on mode
                let new_content = if let Some(pattern) = sed_pattern {
                    // SED mode
                    match self.apply_sed_replacement(&current_content, pattern, new) {
                        Ok(result) => result,
                        Err(e) => {
                            return ToolResult::Error(format!("SED replacement failed: {}", e))
                        }
                    }
                } else if let Some(old) = old_text {
                    // Exact match mode
                    if !current_content.contains(old) {
                        return ToolResult::Error(format!(
                            "Old text not found in file: {}",
                            path
                        ));
                    }
                    current_content.replacen(old, new, 1)
                } else {
                    // Simple append (if no old_text or sed_pattern)
                    format!("{}\n{}", current_content.trim_end().trim(), new)
                };

                // Check for actual changes
                if new_content == current_content {
                    return ToolResult::Success(json!({
                        "path": path,
                        "success": true,
                        "changes_made": false,
                        "message": "No changes needed - content already matches"
                    }));
                }

                // Generate preview if requested or always enabled
                let preview_diff = if self.enable_preview {
                    let diff = self.generate_diff(&current_content, &new_content);
                    Some(diff)
                } else {
                    None
                };

                // If preview only, return preview without writing
                if preview_only {
                    return ToolResult::Success(json!({
                        "path": path,
                        "preview_only": true,
                        "preview_diff": preview_diff,
                        "undo_command": if self.enable_undo {
                            Some(self.generate_undo_command(path))
                        } else {
                            None
                        }
                    }));
                }

                // Write the changes
                match tokio::fs::write(&full_path, &new_content).await {
                    Ok(()) => {
                        let mut response = json!({
                            "path": path,
                            "success": true,
                            "changes_made": true
                        });

                        // Add preview
                        if let Some(diff) = preview_diff {
                            response["preview_diff"] = json!(diff);
                        }

                        // Add undo command
                        if self.enable_undo {
                            response["undo_command"] = json!(self.generate_undo_command(path));
                        }

                        // Verify after edit if requested
                        if verify_after {
                            let verify_count = new_content.lines().count();
                            response["verification"] = json!({
                                "line_count": verify_count,
                                "byte_size": new_content.len()
                            });
                        }

                        ToolResult::Success(response)
                    },
                    Err(e) => ToolResult::Error(format!("Failed to write file: {}", e)),
                }
            }
            _ => ToolResult::Error("Missing required fields".to_string()),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        false
    }

    fn is_destructive(&self, _input: &ToolInput) -> bool {
        false
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        true
    }

    fn get_path(&self, input: &ToolInput) -> Option<String> {
        input.get("path").and_then(|v| v.as_str()).map(|s| s.to_string())
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("replace modify update")
    }
}

/// Diff preview structure
#[derive(Debug, Clone, serde::Serialize)]
pub struct DiffPreview {
    pub changes_count: usize,
    pub hunks: Vec<DiffHunk>,
}

/// A single diff hunk
#[derive(Debug, Clone, serde::Serialize)]
pub struct DiffHunk {
    pub file_line_start: usize,
    pub file_line_end: usize,
    pub original: Vec<(String, String)>, // (type, content) - " ", "-", "+"
    pub modified: Vec<(String, String)>,
}

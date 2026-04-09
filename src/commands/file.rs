//! File command for file operations
//!
//! Provides file manipulation capabilities including viewing, editing,
//! and managing files in the workspace.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;
use std::io::Read;

/// File command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "file", about = "File operations and information")]
pub struct FileCommand {
    /// Operation to perform
    #[clap(short, long, value_enum)]
    pub operation: FileOperation,

    /// File path to operate on
    #[clap(short, long, value_name = "PATH")]
    pub path: Option<String>,

    /// Show detailed information
    #[clap(short, long)]
    pub detailed: bool,

    /// Search pattern (for search operation)
    #[clap(short = 'P', long, value_name = "PATTERN")]
    pub pattern: Option<String>,
}

impl FileCommand {
    pub fn new() -> Self {
        Self {
            operation: FileOperation::Info,
            path: None,
            detailed: false,
            pattern: None,
        }
    }
}

impl Default for FileCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOperation {
    /// Show file information
    Info,
    /// List files in directory
    List,
    /// Find files matching pattern
    Find,
    /// Show file statistics
    Stats,
}

#[async_trait::async_trait]
impl Command for FileCommand {
    fn name(&self) -> &'static str {
        "file"
    }

    fn description(&self) -> &'static str {
        "File operations and workspace information"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        match self.operation {
            FileOperation::Info => {
                if let Some(ref path) = self.path {
                    self.file_info(ctx, path).await
                } else {
                    self.workspace_info(ctx)
                }
            }
            FileOperation::List => self.list_files(ctx),
            FileOperation::Find => self.find_files(ctx),
            FileOperation::Stats => self.file_stats(ctx),
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude file info src/main.rs",
            "claude file list --detailed",
            "claude file find --pattern *.rs",
            "claude file stats --path README.md",
        ]
    }
}

impl FileCommand {
    async fn file_info(&self, ctx: &CommandContext, path: &str) -> Result<CommandResult, CommandError> {
        let file_path = ctx.workspace.join(path);

        if !file_path.exists() {
            return Ok(CommandResult::failed(format!("File not found: {}", path)));
        }

        let metadata = std::fs::metadata(&file_path)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to get file metadata: {}", e)))?;

        let mut sections: Vec<String> = Vec::new();
        sections.push(format!("File: {}", path));
        sections.push(format!("Path: {}", file_path.display()));
        sections.push(format!("Size: {} bytes", metadata.len()));
        sections.push(format!("Modified: {}", {
            use chrono::{DateTime, Local};
            let modified = metadata.modified()
                .map_err(|e| CommandError::ExecutionFailed(format!("Failed to get modified time: {}", e)))?;
            let datetime: DateTime<Local> = modified.into();
            datetime.format("%Y-%m-%d %H:%M:%S").to_string()
        }));

        if metadata.is_file() {
            sections.push("Type: File".to_string());

            if self.detailed {
                // Get file extension
                let extension = file_path.extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("<none>");

                sections.push(format!("Extension: {}", extension));

                // Get line count for text files
                if is_likely_text_file(&file_path) {
                    let content = std::fs::read_to_string(&file_path)
                        .unwrap_or_default();
                    let line_count = content.lines().count();
                    let char_count = content.chars().count();

                    sections.push(format!("Lines: {}", line_count));
                    sections.push(format!("Characters: {}", char_count));
                }
            }
        } else if metadata.is_dir() {
            sections.push("Type: Directory".to_string());

            if self.detailed {
                let entries = std::fs::read_dir(&file_path)
                    .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read directory: {}", e)))?;

                let mut file_count = 0;
                let mut dir_count = 0;

                for entry in entries.flatten() {
                    if let Ok(metadata) = entry.metadata() {
                        if metadata.is_file() {
                            file_count += 1;
                        } else if metadata.is_dir() {
                            dir_count += 1;
                        }
                    }
                }

                sections.push(format!("Contains: {} files, {} directories", file_count, dir_count));
            }
        } else {
            sections.push("Type: Other".to_string());
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "path": path,
                "size": metadata.len(),
                "is_file": metadata.is_file(),
                "is_dir": metadata.is_dir(),
            }),
        ))
    }

    fn workspace_info(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let mut sections: Vec<String> = Vec::new();
        sections.push("Workspace Information:".to_string());
        sections.push(format!("Path: {}", ctx.workspace.display()));
        sections.push(format!("In Git Repository: {}", ctx.in_git_repo()));

        if let Some(branch) = ctx.current_branch() {
            sections.push(format!("Current Branch: {}", branch));
        }

        let metadata = std::fs::metadata(&ctx.workspace)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to get workspace metadata: {}", e)))?;

        sections.push(format!("Workspace Size: {} bytes", metadata.len()));

        if let Ok(git_status) = ctx.git_status() {
            sections.push(format!("Git Status: {} modified, {} untracked",
                git_status.modified,
                git_status.untracked
            ));
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "workspace": ctx.workspace.display().to_string(),
                "is_git_repo": ctx.in_git_repo(),
            }),
        ))
    }

    fn list_files(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let mut files = Vec::new();
        let mut dirs = Vec::new();

        let entries = std::fs::read_dir(&ctx.workspace)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read workspace: {}", e)))?;

        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy().to_string();

            if let Ok(metadata) = entry.metadata() {
                if metadata.is_file() {
                    files.push(name_str);
                } else if metadata.is_dir() {
                    dirs.push(format!("{}/", name_str));
                }
            }
        }

        files.sort();
        dirs.sort();

        let mut sections: Vec<String> = Vec::new();
        sections.push("Files in workspace:".to_string());
        if !dirs.is_empty() {
            for dir in &dirs {
                sections.push(format!("  {}", dir));
            }
        }
        for file in &files {
            sections.push(format!("  {}", file));
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "files": files.len(),
                "directories": dirs.len(),
            }),
        ))
    }

    fn find_files(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let pattern = self.pattern.as_ref()
            .ok_or_else(|| CommandError::Validation("Pattern required for find operation".to_string()))?;

        let mut results = Vec::new();

        let entries = std::fs::read_dir(&ctx.workspace)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read workspace: {}", e)))?;

        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if matches_pattern(name, pattern) {
                    let path = entry.path();
                    let metadata = entry.metadata()
                        .unwrap_or_else(|_| std::fs::metadata(&path).unwrap());

                    results.push(format!("{} ({}, {} bytes)",
                        name,
                        if metadata.is_dir() { "dir" } else { "file" },
                        metadata.len()
                    ));
                }
            }
        }

        if results.is_empty() {
            Ok(CommandResult::partial(
                format!("No files found matching pattern: {}", pattern),
                vec!["Try: *.rs, *.md, file*, etc.".to_string()],
            ))
        } else {
            let message = format!("Files matching '{}':\n{}", pattern, results.join("\n"));

            Ok(CommandResult::success(message))
        }
    }

    fn file_stats(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let path = self.path.as_ref()
            .ok_or_else(|| CommandError::Validation("Path required for stats operation".to_string()))?;

        let file_path = ctx.workspace.join(path);

        if !file_path.exists() {
            return Ok(CommandResult::failed(format!("File not found: {}", path)));
        }

        if !file_path.is_file() {
            return Ok(CommandResult::failed(format!("Not a file: {}", path)));
        }

        let metadata = std::fs::metadata(&file_path)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to get file metadata: {}", e)))?;

        let mut sections: Vec<String> = Vec::new();
        sections.push("File Statistics:".to_string());
        sections.push(format!("Path: {}", file_path.display()));
        sections.push(format!("Size: {} bytes", metadata.len()));

        // Check if it's a text file
        if is_likely_text_file(&file_path) {
            match std::fs::read_to_string(&file_path) {
                Ok(content) => {
                    let line_count = content.lines().count();
                    let word_count = content.split_whitespace().count();
                    let char_count = content.chars().count();

                    sections.push("Content Analysis:".to_string());
                    sections.push(format!("  Lines: {}", line_count));
                    sections.push(format!("  Words: {}", word_count));
                    sections.push(format!("  Characters: {}", char_count));

                    // Get extension
                    if let Some(ext) = file_path.extension() {
                        sections.push(format!("  Extension: {}", ext.to_string_lossy()));
                    }

                    // Estimate bytes per line
                    if line_count > 0 {
                        let avg_line_length = char_count / line_count;
                        sections.push(format!("  Average line length: {} characters", avg_line_length));
                    }
                }
                Err(_) => {
                    sections.push("Content: Binary or unreadable file".to_string());
                }
            }
        } else {
            sections.push("Content: Binary file".to_string());
        }

        // File permissions
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(mode) = metadata.permissions().mode() {
                let permissions = format!("{:o}", mode);
                sections.push(format!("  Permissions: {}", permissions));
            }
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "path": path,
                "size": metadata.len(),
            }),
        ))
    }
}

/// Check if a file is likely a text file based on extension and content
fn is_likely_text_file(path: &Path) -> bool {
    // Common text file extensions
    let text_extensions = [
        "rs", "js", "ts", "jsx", "tsx", "py", "rb", "go", "java", "c", "cpp",
        "h", "hpp", "cs", "swift", "kt", "scala", "php", "sh", "bash", "zsh",
        "md", "txt", "toml", "json", "yaml", "yml", "xml", "html", "css", "scss",
        "sql", "gitignore", "gitattributes", "editorconfig", "env", "dockerfile",
        "makefile", "cmakelists", "pro", "gradle", "pom", "xml",
    ];

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext_lower = ext.to_lowercase();
        if text_extensions.contains(&ext_lower.as_str()) {
            return true;
        }
    }

    // Check content if we can read it
    if let Ok(mut file) = std::fs::File::open(path) {
        let mut buffer = [0u8; 512];
        if file.read_exact(&mut buffer).is_ok() {
            // Check for null bytes (binary indicator)
            if buffer.iter().any(|&b| b == 0) {
                return false;
            }
            // Check if content is mostly ASCII printable
            let printable = buffer.iter().filter(|&&b| (32..=127).contains(&b)).count();
            let ratio = printable as f64 / buffer.len() as f64;
            ratio > 0.7
        } else {
            false
        }
    } else {
        false
    }
}

/// Match a filename against a pattern (supports glob-like patterns)
fn matches_pattern(filename: &str, pattern: &str) -> bool {
    let pattern_lower = pattern.to_lowercase();
    let filename_lower = filename.to_lowercase();

    // Support glob wildcards
    if pattern_lower.contains('*') {
        // Simplified glob matching
        let pattern_bytes = pattern_lower.as_bytes();
        let filename_bytes = filename_lower.as_bytes();

        let mut pattern_idx = 0;
        let mut filename_idx = 0;

        while pattern_idx < pattern_bytes.len() && filename_idx < filename_bytes.len() {
            if pattern_bytes[pattern_idx] == b'*' {
                // Skip wildcard
                pattern_idx += 1;

                // Find next match or just prefix
                if pattern_idx < pattern_bytes.len() {
                    if let Some(next_match) = filename_bytes.iter()
                        .skip(filename_idx)
                        .position(|&c| c == pattern_bytes[pattern_idx])
                    {
                        filename_idx += next_match;
                    } else {
                        return false;
                    }
                }
            } else if pattern_bytes[pattern_idx] == b'?' {
                pattern_idx += 1;
                filename_idx += 1;
            } else if pattern_bytes[pattern_idx] == filename_bytes[filename_idx] {
                pattern_idx += 1;
                filename_idx += 1;
            } else {
                return false;
            }
        }

        // Check if pattern is fully consumed
        if pattern_idx < pattern_bytes.len() {
            // If remaining pattern is just wildcards, accept
            pattern_bytes[pattern_idx..].iter().all(|&b| b == b'*')
        } else {
            // Pattern fully consumed, filename can end
            true
        }
    } else {
        // Simple exact match
        pattern_lower.contains(&filename_lower)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_operation_display() {
        assert_eq!(format!("{:?}", FileOperation::Info), "Info");
        assert_eq!(format!("{:?}", FileOperation::List), "List");
        assert_eq!(format!("{:?}", FileOperation::Find), "Find");
        assert_eq!(format!("{:?}", FileOperation::Stats), "Stats");
    }

    #[test]
    fn test_matches_pattern() {
        assert!(matches_pattern("main.rs", "*.rs"));
        assert!(matches_pattern("Cargo.toml", "*.toml"));
        assert!(matches_pattern("main.rs", "main.*"));
        assert!(matches_pattern("test_main.rs", "*.rs"));
        assert!(!matches_pattern("main.rs", "*.js"));
        assert!(!matches_pattern("main.rs", "test.*"));
    }
}

//! File search tools (Glob, Grep)

use crate::types::{Tool, ToolContext, ToolInput, ToolOutput, ToolResult};
use crate::types::PermissionMode;
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::json;
use std::path::PathBuf;
use tokio::fs;

/// Glob file pattern matching tool
pub struct GlobTool {
    max_results: usize,
}

impl GlobTool {
    pub fn new() -> Self {
        Self {
            max_results: 50,
        }
    }

    pub fn with_max_results(mut self, max: usize) -> Self {
        self.max_results = max;
        self
    }

    async fn glob_files(&self, pattern: &str, base_path: &PathBuf) -> Result<Vec<String>> {
        let mut results = Vec::new();

        let walker = walkdir::WalkDir::new(base_path)
            .follow_links(false)
            .into_iter();

        for entry in walker {
            let entry = entry?.into_path();

            // Skip hidden files and directories
            if entry
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
            {
                continue;
            }

            // Skip node_modules and git
            if entry
                .components()
                .any(|c| {
                    let s = c.as_os_str().to_string_lossy();
                    s == "node_modules" || s == ".git" || s == "target"
                })
            {
                continue;
            }

            if let Ok(rel_path) = entry.strip_prefix(base_path) {
                let path_str = rel_path.to_string_lossy();

                // Simple glob pattern matching
                if self.matches_pattern(&path_str, pattern) {
                    results.push(path_str.to_string());

                    if results.len() >= self.max_results {
                        break;
                    }
                }
            }
        }

        Ok(results)
    }

    fn matches_pattern(&self, path: &str, pattern: &str) -> bool {
        // Simple glob: * matches any sequence, ? matches single char
        let pattern_regex = pattern
            .replace('.', r"\.")
            .replace('*', ".*")
            .replace('?', ".");

        if let Ok(re) = regex::Regex::new(&format!("^{}$", pattern_regex)) {
            re.is_match(path)
        } else {
            // Fallback to simple string matching
            path.contains(&pattern.replace('*', ""))
        }
    }
}

impl Default for GlobTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for GlobTool {
    fn name(&self) -> &'static str {
        "glob"
    }

    fn description(&self) -> &'static str {
        "Find files matching a pattern using glob syntax (* for wildcard). Returns a list of matching file paths."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern (e.g., '*.rs' or 'src/**/*.ts')"
                }
            },
            "required": ["pattern"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let pattern = input
            .get("pattern")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'pattern' field".to_string());

        match pattern {
            Ok(pat) => match self.glob_files(pat, &ctx.cwd).await {
                Ok(files) => ToolResult::Success(json!({
                    "pattern": pat,
                    "files": files,
                    "count": files.len()
                })),
                Err(e) => ToolResult::Error(format!("Glob failed: {}", e)),
            },
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        true
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("find list files search pattern")
    }
}

/// Grep text search tool
pub struct GrepTool {
    max_results: usize,
    case_sensitive: bool,
}

impl GrepTool {
    pub fn new() -> Self {
        Self {
            max_results: 50,
            case_sensitive: false,
        }
    }

    pub fn with_max_results(mut self, max: usize) -> Self {
        self.max_results = max;
        self
    }

    pub fn with_case_sensitive(mut self, cs: bool) -> Self {
        self.case_sensitive = cs;
        self
    }

    async fn grep_files(
        &self,
        pattern: &str,
        base_path: &PathBuf,
        file_pattern: Option<&str>,
    ) -> Result<Vec<GrepResult>> {
        let mut results = Vec::new();

        let walker = walkdir::WalkDir::new(base_path)
            .follow_links(false)
            .into_iter();

        for entry in walker {
            let entry = entry?.into_path();

            // Skip directories and excluded
            if !entry.is_file() {
                continue;
            }

            if let Some(file_pat) = file_pattern {
                let rel_path = entry.strip_prefix(base_path)?;
                let path_str = rel_path.to_string_lossy();
                if !self.matches_pattern(&path_str, file_pat) {
                    continue;
                }
            }

            // Read file and search
            if let Ok(content) = fs::read_to_string(&entry).await {
                if let Some(rel_path) = entry.strip_prefix(base_path).ok() {
                    let matches = self.search_in_content(
                        &content,
                        pattern,
                        rel_path.to_string_lossy().as_ref(),
                    );

                    results.extend(matches);

                    if results.len() >= self.max_results {
                        break;
                    }
                }
            }
        }

        Ok(results)
    }

    fn search_in_content(&self, content: &str, pattern: &str, file_path: &str) -> Vec<GrepResult> {
        let mut results = Vec::new();

        let search_text = if self.case_sensitive {
            content.to_string()
        } else {
            content.to_lowercase()
        };

        let search_pattern = if self.case_sensitive {
            pattern.to_string()
        } else {
            pattern.to_lowercase()
        };

        for (line_num, line) in content.lines().enumerate() {
            let line_search = if self.case_sensitive {
                line.to_string()
            } else {
                line.to_lowercase()
            };

            if line_search.contains(&search_pattern) {
                results.push(GrepResult {
                    file: file_path.to_string(),
                    line_num: line_num + 1,
                    line: line.to_string(),
                });
            }
        }

        results
    }

    fn matches_pattern(&self, path: &str, pattern: &str) -> bool {
        path.contains(&pattern.replace('*', ""))
    }
}

impl Default for GrepTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &'static str {
        "grep"
    }

    fn description(&self) -> &'static str {
        "Search for text patterns in files. Returns matching files and line numbers."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Text pattern to search for"
                },
                "file_pattern": {
                    "type": "string",
                    "description": "Optional file pattern to restrict search (glob syntax)"
                }
            },
            "required": ["pattern"]
        })
    }

    async fn execute(&self, input: ToolInput, ctx: &ToolContext) -> ToolResult {
        let pattern = input
            .get("pattern")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'pattern' field".to_string());

        let file_pattern = input
            .get("file_pattern")
            .and_then(|v| v.as_str());

        match pattern {
            Ok(pat) => match self.grep_files(pat, &ctx.cwd, file_pattern).await {
                Ok(matches) => ToolResult::Success(json!({
                    "pattern": pat,
                    "matches": matches,
                    "count": matches.len()
                })),
                Err(e) => ToolResult::Error(format!("Grep failed: {}", e)),
            },
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        true
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("search find text code")
    }
}

#[derive(Debug, serde::Serialize)]
struct GrepResult {
    file: String,
    line_num: usize,
    line: String,
}

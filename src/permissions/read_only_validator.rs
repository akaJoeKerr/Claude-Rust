//! Read-only validation for tools and commands
//!
//! This module provides comprehensive read-only detection and validation
//! for shell commands, file operations, and other tools.

use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Read-only validation result
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadOnlyStatus {
    /// Operation is definitely read-only
    ReadOnly { reason: String },
    /// Operation definitely writes/modifies
    Write { reason: String },
    /// Unable to determine (ambiguous or unknown)
    Unknown { reason: String },
}

impl ReadOnlyStatus {
    pub fn is_read_only(&self) -> bool {
        matches!(self, ReadOnlyStatus::ReadOnly { .. })
    }

    pub fn is_write(&self) -> bool {
        matches!(self, ReadOnlyStatus::Write { .. })
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, ReadOnlyStatus::Unknown { .. })
    }
}

/// Read-only command classification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadOnlyAnalysis {
    pub command: String,
    pub status: ReadOnlyStatus,
    pub confidence: f32, // 0.0 to 1.0
    pub detected_operations: Vec<String>,
    pub recommendations: Vec<String>,
}

impl ReadOnlyAnalysis {
    /// Create a new read-only analysis
    pub fn new(command: impl Into<String>, status: ReadOnlyStatus) -> Self {
        let cmd = command.into();
        Self {
            command: cmd.clone(),
            status,
            confidence: 0.5,
            detected_operations: Vec::new(),
            recommendations: Vec::new(),
        }
    }

    /// Set confidence level
    pub fn with_confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence.clamp(0.0, 1.0);
        self
    }

    /// Add detected operation
    pub fn with_operation(mut self, op: impl Into<String>) -> Self {
        self.detected_operations.push(op.into());
        self
    }

    /// Add recommendation
    pub fn with_recommendation(mut self, rec: impl Into<String>) -> Self {
        self.recommendations.push(rec.into());
        self
    }
}

/// Read-only validator for shell commands and file operations
pub struct ReadOnlyValidator {
    /// Commands that are always read-only
    read_only_commands: Vec<String>,

    /// Commands that are always write operations
    write_commands: Vec<String>,

    /// Redirection patterns that indicate writes
    write_redirects: Vec<Regex>,

    /// Flags that switch commands to write mode
    write_flags: Regex,

    /// Flags that enforce read-only mode
    read_only_flags: Regex,
}

impl Default for ReadOnlyValidator {
    fn default() -> Self {
        Self::new()
    }
}

impl ReadOnlyValidator {
    /// Create a new read-only validator
    pub fn new() -> Self {
        Self {
            read_only_commands: vec![
                // List/inspection commands
                "ls".to_string(),
                "ll".to_string(),
                "la".to_string(),
                "dir".to_string(),
                "vdir".to_string(),
                // Content reading commands
                "cat".to_string(),
                "less".to_string(),
                "more".to_string(),
                "head".to_string(),
                "tail".to_string(),
                "zcat".to_string(),
                "zless".to_string(),
                // Text analysis/read-only search
                "grep".to_string(),
                "egrep".to_string(),
                "fgrep".to_string(),
                "sed" /* -n for read-only */
                    .to_string(),
                "awk" /* with no writes */
                    .to_string(),
                "sort".to_string(),
                "uniq".to_string(),
                "wc".to_string(),
                "cut".to_string(),
                "paste".to_string(),
                "join".to_string(),
                "diff".to_string(),
                // File info commands
                "file".to_string(),
                "stat".to_string(),
                "du".to_string(),
                "df".to_string(),
                "find".to_string(),
                "locate".to_string(),
                "realpath".to_string(),
                "readlink".to_string(),
                // System info (read-only)
                "ps".to_string(),
                "top".to_string(),
                "htop".to_string(),
                "uptime".to_string(),
                "uname".to_string(),
                "id".to_string(),
                "who".to_string(),
                "whoami".to_string(),
                "w".to_string(),
                // Git read-only commands
                "git diff".to_string(),
                "git status".to_string(),
                "git log".to_string(),
                "git show".to_string(),
                "git branch".to_string(),
                "git tag".to_string(),
                "git reflog".to_string(),
                // Compression read-only
                "tar" /* -tf */
                    .to_string(),
                "zipinfo".to_string(),
                "unzip" /* -l */
                    .to_string(),
                // Network read-only
                "ping" /* typically read-only */
                    .to_string(),
                "traceroute".to_string(),
                "dig".to_string(),
                "nslookup".to_string(),
                // Environment variables (read)
                "printenv".to_string(),
                "env".to_string(),
                "echo".to_string(),
                "printf".to_string(),
            ],

            write_commands: vec![
                // Direct write commands
                "touch".to_string(),
                "mkdir".to_string(),
                "mkfifo".to_string(),
                "mknod".to_string(),
                // File writing
                "tee".to_string(),
                "cp".to_string(),
                "mv".to_string(),
                "rm".to_string(),
                "rmdir".to_string(),
                // Content editors
                "vi".to_string(),
                "vim".to_string(),
                "nano".to_string(),
                "emacs".to_string(),
                "ed".to_string(),
                // Package managers (write)
                "apt".to_string(),
                "apt-get".to_string(),
                "yum".to_string(),
                "dnf".to_string(),
                "pacman".to_string(),
                "npm".to_string(),
                "pip".to_string(),
                // Git write commands
                "git commit".to_string(),
                "git add".to_string(),
                "git checkout" /* modifies files */
                    .to_string(),
                "git reset".to_string(),
                "git revert".to_string(),
                "git clean".to_string(),
                "git push".to_string(),
                "git pull".to_string(),
                "git rebase".to_string(),
                // System config (write)
                "systemctl".to_string(),
                "service".to_string(),
                "sysctl".to_string(),
                // Network write
                "wget" /* downloads (write) */
                    .to_string(),
                "curl" /* -O downloads (write) */
                    .to_string(),
                "ssh" /* not strictly local write but potentially */
                    .to_string(),
            ],

            write_redirects: vec![
                // Output redirections
                Regex::new(r">\s*(\S+)").unwrap(), // > file or >  file
                Regex::new(r">>\s*(\S+)").unwrap(), // >> file
                // Piping to write commands
                Regex::new(r"\|\s*(tee|vi|vim|nano)").unwrap(),
                // Shell internal writes
                Regex::new(r">(/dev/").unwrap(), // > /dev/null (suppression, read-only)
            ],

            write_flags: Regex::new(r"(-i|--interactive|-f|--force|--delete|-O|--output)").unwrap(),

            read_only_flags: Regex::new(
                r"(-n|--dry-run|--quiet|-L|--files-with-matches|-c|--count)",
            )
            .unwrap(),
        }
    }

    /// Analyze a shell command for read-only status
    pub fn analyze_command(&self, command: &str) -> ReadOnlyAnalysis {
        let trimmed = command.trim();
        let (base_cmd, args) = self.parse_command(trimmed);

        // Use lower case for comparison
        let lower_cmd = base_cmd.to_lowercase();

        // Check explicit write commands
        for write_cmd in &self.write_commands {
            if lower_cmd.contains(&write_cmd.to_lowercase()) {
                return ReadOnlyAnalysis::new(
                    command,
                    ReadOnlyStatus::Write {
                        reason: format!(" '{}' is a write operation", write_cmd),
                    },
                )
                .with_confidence(0.95)
                .with_operation(format!("write_command: {}", write_cmd))
                .with_recommendation("Use read-only alternatives or confirm intent".to_string());
            }
        }

        // Check for write redirects
        for redirect_re in &self.write_redirects {
            if let Some(captures) = redirect_re.captures(trimmed) {
                let target = captures.get(1).map(|m| m.as_str()).unwrap_or("");
                if target != "/dev/null" {
                    // Writing to /dev/null is safe
                    return ReadOnlyAnalysis::new(
                        command,
                        ReadOnlyStatus::Write {
                            reason: format!(
                                "Write redirection detected: '{}'",
                                captures.get(0).unwrap().as_str()
                            ),
                        },
                    )
                    .with_confidence(0.90)
                    .with_operation(format!("redirect: {:?}", captures.get(0).unwrap().as_str()))
                    .with_recommendation("Remove redirect or use read-only mode".to_string());
                }
            }
        }

        // Check explicit read-only commands with write flags
        if self.write_flags.is_match(trimmed) {
            for ro_cmd in &self.read_only_commands {
                if lower_cmd.contains(&ro_cmd.to_lowercase()) {
                    return ReadOnlyAnalysis::new(
                        command,
                        ReadOnlyStatus::Write {
                            reason: format!(" '{}' with write flags in read-only mode", ro_cmd),
                        },
                    )
                    .with_confidence(0.85)
                    .with_operation("write_flags_detected".to_string())
                    .with_recommendation("Review flags or use read-only alternatives".to_string());
                }
            }
        }

        // Check simple read-only commands
        for ro_cmd in &self.read_only_commands {
            if lower_cmd.contains(&ro_cmd.to_lowercase()) {
                // Special case: sed can be write with -i, grep can write with output redirect
                if lower_cmd.contains("sed")
                    && (trimmed.contains("-i") || trimmed.contains("--in-place"))
                {
                    continue; // Fall through to ambiguous case
                }

                return ReadOnlyAnalysis::new(
                    command,
                    ReadOnlyStatus::ReadOnly {
                        reason: format!(" '{}' is a read-only operation", ro_cmd),
                    },
                )
                .with_confidence(0.90)
                .with_operation(format!("read_only_command: {}", ro_cmd));
            }
        }

        // Check for read-only flags
        if self.read_only_flags.is_match(trimmed) {
            return ReadOnlyAnalysis::new(
                command,
                ReadOnlyStatus::ReadOnly {
                    reason: "Read-only flags detected (--dry-run, -n, etc)".to_string(),
                },
            )
            .with_confidence(0.75)
            .with_operation("read_only_flags".to_string());
        }

        // Default: unknown/ambiguous
        ReadOnlyAnalysis::new(
            command,
            ReadOnlyStatus::Unknown {
                reason: "Unable to determine read-only status - manual review required".to_string(),
            },
        )
        .with_confidence(0.30)
        .with_recommendation("Run in dry-run mode first or confirm intent".to_string())
    }

    /// Validate if a tool operation is read-only
    pub fn validate_tool_operation(
        &self,
        tool_name: &str,
        input: &serde_json::Value,
    ) -> Result<ReadOnlyAnalysis> {
        let status = match tool_name {
            // Known read-only tools
            "file_read" | "web_fetch" | "web_search" | "glob" | "grep" => {
                ReadOnlyStatus::ReadOnly {
                    reason: format!(" '{}' is a read-only tool", tool_name),
                }
            }

            // Known write tools
            "file_write" | "file_edit" | "bash" | "powershell" => ReadOnlyStatus::Write {
                reason: format!(" '{}' is a write-capable tool", tool_name),
            },

            // Ambiguous tools (need detailed inspection)
            "agent" | "custom_agent" => {
                // Agent may perform arbitrary operations
                ReadOnlyStatus::Unknown {
                    reason: format!(" '{}' may perform arbitrary operations", tool_name),
                }
            }

            _ => ReadOnlyStatus::Unknown {
                reason: format!("Unknown tool: '{}'", tool_name),
            },
        };

        Ok(ReadOnlyAnalysis::new(tool_name, status).with_confidence(0.80))
    }

    /// Check command path for write operations
    pub fn check_path_write_operation(&self, path: &str, operation: &str) -> ReadOnlyStatus {
        let lower_path = path.to_lowercase();

        match operation {
            "read" | "list" | "stat" | "inspect" => ReadOnlyStatus::ReadOnly {
                reason: "Path operation is read-only".to_string(),
            },
            "write" | "create" | "delete" | "modify" | "move" | "copy" => ReadOnlyStatus::Write {
                reason: format!("Path operation '{}' modifies filesystem", operation),
            },
            _ => ReadOnlyStatus::Unknown {
                reason: format!("Unknown path operation: '{}'", operation),
            },
        }
    }

    /// Parse command into base and arguments
    fn parse_command(&self, command: &str) -> (String, String) {
        let parts: Vec<&str> = command.split_whitespace().collect();
        if parts.is_empty() {
            return (String::new(), String::new());
        }

        let base = parts[0].to_string();
        let args = if parts.len() > 1 {
            parts[1..].join(" ")
        } else {
            String::new()
        };

        (base, args)
    }

    /// Export analysis as JSON
    pub fn export_analysis_as_json(&self, analysis: &ReadOnlyAnalysis) -> Result<String> {
        let json = serde_json::to_string_pretty(analysis)
            .context("Failed to serialize read-only analysis")?;
        Ok(json)
    }
}

/// Unit tests
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_read_only_detection() {
        let validator = ReadOnlyValidator::new();

        let analysis = validator.analyze_command("cat file.txt");
        assert!(analysis.status.is_read_only());
        assert!(analysis.confidence > 0.8);
    }

    #[test]
    fn test_write_detection() {
        let validator = ReadOnlyValidator::new();

        let analysis = validator.analyze_command("echo 'hello' > output.txt");
        assert!(analysis.status.is_write());
    }

    #[test]
    fn test_unknown_detection() {
        let validator = ReadOnlyValidator::new();

        let analysis = validator.analyze_command("unknown_command opt1 opt2");
        assert!(analysis.status.is_unknown());
        assert!(analysis.confidence < 0.5);
    }

    #[test]
    fn test_git_read_only() {
        let validator = ReadOnlyValidator::new();

        let analysis = validator.analyze_command("git log --oneline");
        assert!(analysis.status.is_read_only());
    }

    #[test]
    fn test_git_write() {
        let validator = ReadOnlyValidator::new();

        let analysis = validator.analyze_command("git add file.txt");
        assert!(analysis.status.is_write());
    }

    #[test]
    fn test_tool_validation() {
        let validator = ReadOnlyValidator::new();

        let ro_analysis = validator
            .validate_tool_operation("file_read", &json!({"path": "test.txt"}))
            .unwrap();
        assert!(ro_analysis.status.is_read_only());

        let w_analysis = validator
            .validate_tool_operation(
                "file_write",
                &json!({"path": "test.txt", "contents": "hello"}),
            )
            .unwrap();
        assert!(w_analysis.status.is_write());
    }
}

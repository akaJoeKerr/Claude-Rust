//! Enhanced/bash security analysis with script content inspection
//!
//! This module provides comprehensive security analysis for bash commands,
//! including pattern detection, command chain analysis, and variable expansion safety.

use crate::permissions::ReversibilityResult;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Enhanced bash command safety analysis result
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BashSecurityResult {
    /// Overall safety score (0-100, 100 = safest)
    pub safety_score: u8,

    /// Whether the command is considered safe to execute
    pub is_safe: bool,

    /// Primary reason for safety decision
    pub reason: String,

    /// Detected dangerous patterns
    pub dangerous_patterns: Vec<DangerousPattern>,

    /// Command chain analysis
    pub chain_analysis: CommandChain,

    /// Reversibility information (if available)
    pub reversibility: Option<ReversibilityResult>,

    /// Suggestions for safer execution
    pub suggestions: Vec<String>,
}

/// Dangerous pattern detected in command
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DangerousPattern {
    /// Pattern type (e.g., "deletion", "overwrites")
    pub pattern_type: String,

    /// The actual pattern string
    pub pattern: String,

    /// Severity level (0-10, 10 = most severe)
    pub severity: u8,

    /// Description of why this is dangerous
    pub description: String,
}

/// Command chain analysis
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandChain {
    /// Whether command uses pipes
    pub uses_pipes: bool,

    /// Whether command uses output redirection
    pub uses_redirection: bool,

    /// Number of sub-commands
    pub subcommand_count: usize,

    /// Commands in the chain
    pub commands: Vec<String>,

    /// Logical operators used (&&, ||, ;)
    pub logical_operators: Vec<String>,
}

/// Enhanced Bash Security Analyzer
pub struct BashSecurityAnalyzer {
    /// Pre-approved command patterns (whitelist)
    preapproved_patterns: Vec<String>,

    /// Always-deny patterns (blacklist)
    always_deny_patterns: Vec<String>,

    /// Tracked file extensions (files that are in version control)
    tracked_extensions: HashSet<String>,
}

impl Default for BashSecurityAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl BashSecurityAnalyzer {
    pub fn new() -> Self {
        Self {
            preapproved_patterns: vec![
                "git status".to_string(),
                "git diff".to_string(),
                "git log".to_string(),
                "git show".to_string(),
                "git branch".to_string(),
                "git tag".to_string(),
                "git remote".to_string(),
                "echo".to_string(),
                "printf".to_string(),
                "pwd".to_string(),
                "cd".to_string(),
                "ls".to_string(),
                "cat".to_string(),
                "head".to_string(),
                "tail".to_string(),
                "wc".to_string(),
                "grep".to_string(),
                "find".to_string(),
            ],
            always_deny_patterns: vec![
                "rm -rf /".to_string(),        // Never accept root deletion
                "rm -rf /*".to_string(),       // Never accept root children deletion
                "dd if=/dev/zero".to_string(), // Never accept disk wipe
                "mkfs".to_string(),            // Never accept filesystem format
                "format c:".to_string(),       // Never accept Windows format
                "> /dev/sda".to_string(),      // Never accept direct disk write
                ":(){ :|:& };:".to_string(),   // Bash fork bomb
            ],
            tracked_extensions: HashSet::new(), // Will be populated from git
        }
    }

    /// Analyze a bash command for security implications
    pub fn analyze(&self, command: &str) -> BashSecurityResult {
        let cmd_lower = command.to_lowercase();

        // Check always-deny patterns first
        for deny_pattern in &self.always_deny_patterns {
            if cmd_lower.contains(&deny_pattern.to_lowercase()) {
                return self.create_deny_result(
                    command,
                    format!("Command contains blacklisted pattern: {}", deny_pattern),
                    vec![DangerousPattern {
                        pattern_type: "blacklisted".to_string(),
                        pattern: deny_pattern.clone(),
                        severity: 10,
                        description: "This pattern is explicitly prohibited due to extreme danger"
                            .to_string(),
                    }],
                );
            }
        }

        // Check pre-approved patterns
        for approve_pattern in &self.preapproved_patterns {
            if cmd_lower.starts_with(&approve_pattern.to_lowercase()) {
                return BashSecurityResult {
                    safety_score: 100,
                    is_safe: true,
                    reason: format!(
                        "Command starts with pre-approved pattern: {}",
                        approve_pattern
                    ),
                    dangerous_patterns: vec![],
                    chain_analysis: self.analyze_command_chain(command),
                    reversibility: None,
                    suggestions: vec![],
                };
            }
        }

        // Detect dangerous patterns
        let dangerous_patterns = self.detect_dangerous_patterns(&cmd_lower);

        // Analyze command chain
        let chain_analysis = self.analyze_command_chain(command);

        // Calculate safety score
        let base_score: u8 = 100;
        let deduction = dangerous_patterns.iter().map(|p| p.severity).sum::<u8>();
        let safety_score = base_score.saturating_sub(deduction);

        let is_safe = safety_score >= 50; // Threshold for safety

        let reason = if is_safe {
            format!("Command appears safe (safety score: {}/100)", safety_score)
        } else {
            format!(
                "Command risks detected (safety score: {}/100)",
                safety_score
            )
        };

        let suggestions = self.generate_suggestions(&dangerous_patterns, &chain_analysis);

        BashSecurityResult {
            safety_score,
            is_safe,
            reason,
            dangerous_patterns,
            chain_analysis,
            reversibility: None, // Will be set by caller
            suggestions,
        }
    }

    /// Detect dangerous patterns in command
    fn detect_dangerous_patterns(&self, cmd_lower: &str) -> Vec<DangerousPattern> {
        let mut patterns = Vec::new();

        // Deletion patterns
        if cmd_lower.contains("rm -rf") {
            patterns.push(DangerousPattern {
                pattern_type: "deletion".to_string(),
                pattern: "rm -rf".to_string(),
                severity: 9,
                description: "Force deletion of directory tree without confirmation".to_string(),
            });
        }

        if cmd_lower.contains("rm -r") {
            patterns.push(DangerousPattern {
                pattern_type: "deletion".to_string(),
                pattern: "rm -r".to_string(),
                severity: 7,
                description: "Recursive deletion of directories".to_string(),
            });
        }

        if cmd_lower.contains("del /f") || cmd_lower.contains("del /q") {
            patterns.push(DangerousPattern {
                pattern_type: "deletion".to_string(),
                pattern: "del /f".to_string(),
                severity: 8,
                description: "Force deletion on Windows without confirmation".to_string(),
            });
        }

        // File overwrite patterns
        if cmd_lower.contains("> /dev/null")
            && (cmd_lower.contains("rm") || cmd_lower.contains("mv"))
        {
            patterns.push(DangerousPattern {
                pattern_type: "overwrites".to_string(),
                pattern: "> /dev/null combined with deletion".to_string(),
                severity: 8,
                description: "Combining deletion with output suppression may hide errors"
                    .to_string(),
            });
        }

        if cmd_lower.starts_with("cat >") || cmd_lower.starts_with("echo >") {
            patterns.push(DangerousPattern {
                pattern_type: "overwrites".to_string(),
                pattern: "> (output redirection)".to_string(),
                severity: 6,
                description: "Completely overwrites file content".to_string(),
            });
        }

        // Disk/Storage patterns
        if cmd_lower.contains("dd if=") {
            patterns.push(DangerousPattern {
                pattern_type: "storage".to_string(),
                pattern: "dd if=".to_string(),
                severity: 10,
                description: "Disk write operations can destroy data or corrupt filesystems"
                    .to_string(),
            });
        }

        if cmd_lower.contains("mkfs.") {
            patterns.push(DangerousPattern {
                pattern_type: "storage".to_string(),
                pattern: "mkfs".to_string(),
                severity: 10,
                description: "Filesystem formatting destroys all data on target".to_string(),
            });
        }

        if cmd_lower.contains("truncate -s0") {
            patterns.push(DangerousPattern {
                pattern_type: "destructive".to_string(),
                pattern: "truncate -s0".to_string(),
                severity: 7,
                description: "Reduces file size to zero, erasing content".to_string(),
            });
        }

        // System patterns
        if cmd_lower.contains("shutdown") || cmd_lower.contains("reboot") {
            patterns.push(DangerousPattern {
                pattern_type: "system".to_string(),
                pattern: "shutdown/reboot".to_string(),
                severity: 6,
                description: "System power operation may interrupt workflows".to_string(),
            });
        }

        // Fork bomb detection
        if cmd_lower.contains(":(){") && cmd_lower.contains(":|:&") {
            patterns.push(DangerousPattern {
                pattern_type: "dos".to_string(),
                pattern: "bash fork bomb".to_string(),
                severity: 10,
                description: "Funtional recursion that can crash the system".to_string(),
            });
        }

        patterns
    }

    /// Analyze command chain structure
    fn analyze_command_chain(&self, command: &str) -> CommandChain {
        let uses_pipes = command.contains("|");
        let uses_redirection =
            command.contains(">") || command.contains(">>") || command.contains("<");

        let logical_operators: Vec<String> = command
            .split_whitespace()
            .filter(|s| *s == "&&" || *s == "||" || *s == ";" || *s == "&")
            .map(|s| s.to_string())
            .collect();

        // Split by logical operators to get subcommands
        let mut subcommands = Vec::new();
        for s in command.split(&['&', '|', ';'][..]) {
            let trimmed = s.trim();
            if !trimmed.is_empty() && !trimmed.contains("&&") && !trimmed.contains("||") {
                subcommands.push(trimmed.to_string());
            }
        }

        CommandChain {
            uses_pipes,
            uses_redirection,
            subcommand_count: subcommands.len(),
            commands: subcommands,
            logical_operators,
        }
    }

    /// Generate safety suggestions
    fn generate_suggestions(
        &self,
        dangerous_patterns: &[DangerousPattern],
        chain_analysis: &CommandChain,
    ) -> Vec<String> {
        let mut suggestions = Vec::new();

        for pattern in dangerous_patterns.iter().take(3) {
            // Limit to top 3
            match pattern.pattern_type.as_str() {
                "deletion" => {
                    suggestions.push(format!(
                        "Consider using 'git add' and 'git rm' tracked files to keep history"
                    ));
                    suggestions
                        .push("Add '-i' flag for interactive deletion confirmation".to_string());
                }
                "overwrites" => {
                    suggestions.push("Use '>>' for appending instead of overwriting".to_string());
                    suggestions
                        .push("Consider creating backup before file modification".to_string());
                }
                "storage" => {
                    suggestions.push("Double-check target path before disk operations".to_string());
                    suggestions.push(
                        "Consider using dd option 'status=progress' for monitoring".to_string(),
                    );
                }
                _ => {}
            }
        }

        if chain_analysis.uses_pipes {
            suggestions.push("Piped commands should be tested individually first".to_string());
        }

        if chain_analysis.uses_redirection {
            suggestions.push("Verify output paths exist before redirection".to_string());
        }

        if chain_analysis.logical_operators.contains(&"&&".to_string()) {
            suggestions
                .push("Consider using 'set -e' to stop on first error in scripts".to_string());
        }

        suggestions
    }

    /// Create a deny result with given reason and patterns
    fn create_deny_result(
        &self,
        command: &str,
        reason: String,
        patterns: Vec<DangerousPattern>,
    ) -> BashSecurityResult {
        BashSecurityResult {
            safety_score: 0,
            is_safe: false,
            reason,
            dangerous_patterns: patterns,
            chain_analysis: self.analyze_command_chain(command),
            reversibility: None,
            suggestions: vec!["This operation is not allowed for safety reasons".to_string()],
        }
    }

    /// Add tracked file extension
    pub fn add_tracked_extension(&mut self, ext: String) {
        self.tracked_extensions.insert(ext);
    }

    /// Set pre-approved patterns
    pub fn with_preapproved_patterns(mut self, patterns: Vec<String>) -> Self {
        self.preapproved_patterns = patterns;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_always_deny_patterns() {
        let analyzer = BashSecurityAnalyzer::new();

        let result = analyzer.analyze("rm -rf /");
        assert!(!result.is_safe);
        assert_eq!(result.dangerous_patterns[0].severity, 10);
    }

    #[test]
    fn test_preapproved_patterns() {
        let analyzer = BashSecurityAnalyzer::new();

        let result = analyzer.analyze("git status");
        assert!(result.is_safe);
        assert_eq!(result.safety_score, 100);
    }

    #[test]
    fn test_command_chain_analysis() {
        let analyzer = BashSecurityAnalyzer::new();

        let result = analyzer.analyze("cat file.txt | grep pattern && echo done");
        assert!(result.chain_analysis.uses_pipes);
        assert_eq!(result.chain_analysis.logical_operators, vec!["&&"]);
        assert!(result.chain_analysis.subcommand_count > 1);
    }

    #[test]
    fn test_dangerous_patterns_detection() {
        let analyzer = BashSecurityAnalyzer::new();

        let result = analyzer.analyze("dd if=/dev/zero of=file bs=1M");
        assert!(!result.is_safe);
        assert!(!result.dangerous_patterns.is_empty());
    }
}

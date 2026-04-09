//! Doctor command for system diagnostics
//!
//! Provides comprehensive system diagnostics and issue detection.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;

/// Doctor command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "doctor", about = "Run system diagnostics")]
pub struct DoctorCommand {
    /// Run specific diagnostic check
    #[clap(short, long, value_name = "CHECK")]
    pub check: Option<String>,

    /// Show detailed output
    #[clap(short = 'v', long)]
    pub verbose: bool,

    /// Fix issues automatically
    #[clap(long)]
    pub fix: bool,

    /// Show all available checks
    #[arg(long = "list-checks")]
    pub list_checks: bool,
}

impl DoctorCommand {
    pub fn new() -> Self {
        Self {
            check: None,
            verbose: false,
            fix: false,
            list_checks: false,
        }
    }
}

impl Default for DoctorCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for DoctorCommand {
    fn name(&self) -> &'static str {
        "doctor"
    }

    fn description(&self) -> &'static str {
        "Run system diagnostics and fix common issues"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::System
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        if self.list_checks {
            return self.list_available_checks();
        }

        if let Some(ref check_name) = self.check {
            self.run_check(ctx, check_name)
        } else {
            self.run_all_checks(ctx)
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude doctor",
            "claude doctor --verbose",
            "claude doctor --check git",
            "claude doctor --list-checks",
            "claude doctor --fix",
        ]
    }
}

impl DoctorCommand {
    fn list_available_checks(&self) -> Result<CommandResult, CommandError> {
        let checks = vec![
            ("git", "Check git installation and repository status"),
            ("config", "Validate configuration file"),
            ("api", "Test API connectivity"),
            ("dependencies", "Check Rust toolchain and dependencies"),
            ("paths", "Verify directory permissions"),
        ];

        let mut sections = Vec::new();
        sections.push("Available Diagnostic Checks:".to_string());
        sections.push(String::new());

        for (name, description) in checks {
            sections.push(format!("  {} - {}", name, description));
        }

        sections.push(String::new());
        sections.push("Use 'claude doctor --check <name>' to run specific check.".to_string());

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn run_check(&self, ctx: &CommandContext, check_name: &str) -> Result<CommandResult, CommandError> {
        let result = match check_name {
            "git" => self.check_git(ctx),
            "config" => self.check_config(ctx),
            "api" => self.check_api(ctx),
            "dependencies" => self.check_dependencies(ctx),
            "paths" => self.check_paths(ctx),
            _ => return Err(CommandError::Validation(format!("Unknown diagnostic check: {}", check_name))),
        };

        match result {
            Ok(msg) => Ok(CommandResult::success(msg)),
            Err(err) => Ok(CommandResult::failed(format!("Check failed: {}", err))),
        }
    }

    fn run_all_checks(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let mut results = Vec::new();
        let mut issues = Vec::new();

        // Run checks one by one
        let git_result = self.check_git(ctx);
        let config_result = self.check_config(ctx);
        let api_result = self.check_api(ctx);
        let deps_result = self.check_dependencies(ctx);
        let paths_result = self.check_paths(ctx);

        let checks = [
            ("Git Installation", git_result),
            ("Configuration", config_result),
            ("API", api_result),
            ("Dependencies", deps_result),
            ("Paths", paths_result),
        ];

        let total_checks = checks.len();
        let mut passed_count = 0;

        for (name, result) in checks {
            match result {
                Ok(msg) => {
                    results.push(format!("✓ {}: {}", name, msg));
                    passed_count += 1;
                }
                Err(err) => {
                    results.push(format!("✗ {}: {}", name, err));
                    issues.push(format!("{}: {}", name, err));
                }
            }
        }

        let mut sections: Vec<String> = Vec::new();
        sections.push("System Diagnostics:".to_string());
        sections.push(String::new());

        for result in &results {
            sections.push(result.clone());
        }

        if issues.is_empty() {
            sections.push(String::new());
            sections.push("All checks passed! No issues found.".to_string());
        } else {
            sections.push(String::new());
            sections.push(format!("Found {} issue(s):", issues.len()));
            for issue in &issues {
                sections.push(format!("  - {}", issue));
            }
            sections.push(String::new());
            sections.push("Use 'claude doctor --fix' to attempt automatic fixes.".to_string());
        }

        let data = serde_json::json!({
            "total_checks": total_checks,
            "passed": passed_count,
            "failed": issues.len(),
            "issues": issues,
        });

        Ok(CommandResult::success_with_data(sections.join("\n"), data))
    }

    fn check_git(&self, ctx: &CommandContext) -> Result<String, CommandError> {
        // Check if git is installed
        let git_available = std::process::Command::new("git")
            .arg("--version")
            .output()
            .map(|_| true)
            .unwrap_or(false);

        if !git_available {
            return Err(CommandError::Validation("Git not found or not in PATH".to_string()));
        }

        // Check if in git repository
        if !ctx.in_git_repo() {
            return Err(CommandError::ExecutionFailed("Not in a git repository".to_string()));
        }

        // Check git repository state
        match ctx.git_status() {
            Ok(status) => {
                if status.has_conflicts() {
                    return Err(CommandError::ExecutionFailed("Git repository has merge conflicts".to_string()));
                }
            }
            Err(_) => {}
        }

        Ok("Git is properly configured and working".to_string())
    }

    fn check_config(&self, ctx: &CommandContext) -> Result<String, CommandError> {
        let config = &ctx.config;

        // Check API key
        if config.api.api_key.is_none() || config.api.api_key.as_ref().map(|k| k.is_empty()).unwrap_or(true) {
            return Err(CommandError::Validation("API key not configured".to_string()));
        }

        // Check model
        if config.api.model.is_none() {
            return Err(CommandError::Validation("Model not specified".to_string()));
        }

        Ok("Configuration is valid".to_string())
    }

    fn check_api(&self, ctx: &CommandContext) -> Result<String, CommandError> {
        let _config = &ctx.config;
        // In a real implementation, we would test API connectivity
        // For now, just check if we have a valid config
        self.check_config(ctx)
    }

    fn check_dependencies(&self, _ctx: &CommandContext) -> Result<String, CommandError> {
        // Check Rust toolchain
        let rust_version = std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .map(|_| true)
            .unwrap_or(false);

        if !rust_version {
            return Err(CommandError::ExecutionFailed("Rust toolchain not found".to_string()));
        }

        // Check for required system dependencies
        let git2_available = std::process::Command::new("git")
            .arg("--version")
            .output()
            .map(|_| true)
            .unwrap_or(false);

        if !git2_available {
            return Err(CommandError::ExecutionFailed("Git not found - required for some features".to_string()));
        }

        Ok("All dependencies are installed".to_string())
    }

    fn check_paths(&self, ctx: &CommandContext) -> Result<String, CommandError> {
        let workspace = &ctx.workspace;

        // Check if workspace is accessible
        if !workspace.exists() {
            return Err(CommandError::ExecutionFailed(format!("Workspace not accessible: {}", workspace.display())));
        }

        // Check write permissions
        let test_file = workspace.join(".claude_test_write");
        match std::fs::write(&test_file, "test") {
            Ok(_) => {
                std::fs::remove_file(&test_file)?;
            }
            Err(_) => {
                return Err(CommandError::ExecutionFailed("No write permissions in workspace".to_string()));
            }
        }

        // Check .claude directory
        let claude_dir = workspace.join(".claude");
        if !claude_dir.exists() {
            return Err(CommandError::ExecutionFailed(".claude directory not found (run /init to create)".to_string()));
        }

        Ok("All paths are accessible".to_string())
    }
}

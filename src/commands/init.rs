//! Init command for project initialization
//!
//! This command initializes a claude-rs project by creating configuration
//! files, detecting project structure, and setting up git integration.

use anyhow::Result;
use clap::{Args, Parser};
use std::fs;
use std::path::{Path, PathBuf};
use async_trait::async_trait;
use crate::command::{
    Command, CommandContext, CommandResult, CommandError, CommandCategory,
};

/// Init command structure with clap args
#[derive(Parser, Debug, Clone)]
#[command(name = "init", about = "Initialize a claude-rs project")]
pub struct InitCommand {
    /// Force initialization even if already initialized
    #[clap(short, long)]
    pub force: bool,
    
    /// Skip git initialization
    #[clap(short, long)]
    pub skip_git: bool,
    
    /// Create example config
    #[clap(short, long)]
    pub with_examples: bool,
}

impl InitCommand {
    /// Create a new init command
    pub fn new() -> Self {
        Self {
            force: false,
            skip_git: false,
            with_examples: false,
        }
    }
    
    /// Set force flag
    pub fn with_force(mut self, force: bool) -> Self {
        self.force = force;
        self
    }
    
    /// Set skip git flag
    pub fn with_skip_git(mut self, skip: bool) -> Self {
        self.skip_git = skip;
        self
    }
    
    /// Set with examples flag
    pub fn with_examples(mut self, examples: bool) -> Self {
        self.with_examples = examples;
        self
    }
    
    /// Detect project type
    fn detect_project_type(&self, workspace: &Path) -> ProjectType {
        let workspace_str = workspace.to_str().unwrap_or("");
        
        // Check for common project files
        if workspace.join("Cargo.toml").exists() {
            ProjectType::Rust
        } else if workspace.join("package.json").exists() {
            ProjectType::JavaScript
        } else if workspace.join("pyproject.toml").exists() || workspace.join("requirements.txt").exists() {
            ProjectType::Python
        } else if workspace.join("go.mod").exists() {
            ProjectType::Go
        } else if workspace.join("pom.xml").exists() {
            ProjectType::Java
        } else if workspace.join("build.gradle").exists() {
            ProjectType::Java
        } else {
            ProjectType::Generic
        }
    }
}

impl Default for InitCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for InitCommand {
    fn name(&self) -> &'static str {
        "init"
    }
    
    fn description(&self) -> &'static str {
        "Initialize a claude-rs project with configuration and git integration"
    }
    
    fn requires_workspace(&self) -> bool {
        false
    }
    
    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }
    
    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let workspace = ctx.workspace.clone();
        
        // Check if already initialized
        let initialized = workspace.join(".claude").exists() || workspace.join(".clauderc").exists();
        
        if !self.force && initialized {
            return Ok(CommandResult::partial(
                "Project already initialized",
                vec![
                    "Use --force to reinitialize".to_string(),
                    format!("Config directory: {}", workspace.join(".claude").display()),
                ],
            ));
        }
        
        // Detect project type
        let project_type = {
            let ws_str = workspace.display().to_string();
            if workspace.join("Cargo.toml").exists() {
                "rust".to_string()
            } else if workspace.join("package.json").exists() {
                "javascript".to_string()
            } else if workspace.join("pyproject.toml").exists() || workspace.join("requirements.txt").exists() {
                "python".to_string()
            } else if workspace.join("go.mod").exists() {
                "go".to_string()
            } else if workspace.join("pom.xml").exists() || workspace.join("build.gradle").exists() {
                "java".to_string()
            } else {
                "generic".to_string()
            }
        };
        
        // Create .claude directory
        let claude_dir = workspace.join(".claude");
        fs::create_dir_all(&claude_dir)
            .map_err(|e| CommandError::ExecutionFailed(format!(
                "Failed to create .claude directory: {}", e
            )))?;
        
        // Create config content
        let project_name = workspace.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project");
        
        let mut config = format!(
r#"
# Claude.rs Project Configuration
# Generated automatically by claude init

[project]
name = "{}"
type = "{}"
workspace = "{}"

[permissions]
mode = "default"  # Options: ask, default, accept-edits, bypass

[tools]
# Enable/disable specific tools
bash = true
powershell = true  # Windows only
web_fetch = true
web_search = true
file_edit = true

[gateway]
# Gateway configuration (if applicable)
bind = "0.0.0.0"
port = 8080

[models]
# Model configuration
default_provider = "anthropic"
max_tokens = 4096
temperature = 0.7
"#,
            project_name,
            project_type,
            workspace.display()
        );
        
        if self.with_examples {
            config.push_str("\n\n[examples]");
            config.push_str("# Example: Show usage examples on startup\n");
            config.push_str("show_on_start = true\n");
            config.push_str("\n[advanced]\n");
            config.push_str("# Advanced settings\n");
            config.push_str("# experimental_features = false\n");
            config.push_str("# verbose_logging = false\n");
        }
        
        let config = config.trim().to_string();
        let config_path = claude_dir.join("config.toml");
        fs::write(&config_path, &config)
            .map_err(|e| CommandError::ExecutionFailed(format!(
                "Failed to write config: {}", e
            )))?;
        
        // Initialize git
        let git_status = if !self.skip_git {
            let git_dir = workspace.join(".git");
            if git_dir.exists() {
                "exists".to_string()
            } else {
                match git2::Repository::init(&workspace) {
                    Ok(_) => {
                        // Create .gitignore if needed
                        let gitignore = workspace.join(".gitignore");
                        if !gitignore.exists() {
                            let gitignore_content = r#"# Claude.rs
.claude/
.claude-logs/

# Common programming patterns
target/
build/
*.o
*.so
*.dylib
*.dll
*.exe

# Dependencies
node_modules/
 vendor/
 .venv/
 venv/

# IDE
.vscode/
.idea/

# OS
.DS_Store
Thumbs.db

# Logs
*.log
"#;
                            if let Err(e) = fs::write(&gitignore, gitignore_content) {
                                return Ok(CommandResult::partial_with_data(
                                    "Project initialized (git ignore creation failed)",
                                    vec![format!("Failed to create .gitignore: {}", e)],
                                    serde_json::json!({
                                        "config_path": config_path.display().to_string(),
                                        "project_type": project_type,
                                        "git_status": "partial",
                                    }),
                                ));
                            }
                        }
                        "initialized".to_string()
                    },
                    Err(e) => {
                        return Ok(CommandResult::partial_with_data(
                            "Project initialized (git init failed)",
                            vec![format!("Git error: {}", e)],
                            serde_json::json!({
                                "config_path": config_path.display().to_string(),
                                "project_type": project_type,
                                "git_status": "skipped",
                                "git_error": e.to_string(),
                            }),
                        ));
                    }
                }
            }
        } else {
            "skipped".to_string()
        };
        
        // Build result
        let message = format!(
            "Project initialized successfully in {}",
            workspace.display()
        );
        
        let mut warnings = vec![
            format!("Project type detected: {}", project_type),
            format!("Config created at: {}", config_path.display()),
            format!("Git status: {}", git_status),
        ];
        
        // Check for git
        let git_exists = std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok();
        
        if !git_exists {
            warnings.push("Git is not installed or not in PATH".to_string());
        }
        
        Ok(CommandResult::partial_with_data(
            message,
            warnings,
            serde_json::json!({
                "workspace": workspace.display().to_string(),
                "project_type": project_type,
                "config_path": config_path.display().to_string(),
                "git_status": git_status,
                "git_installed": git_exists,
            }),
        ))
    }
    
    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude init",
            "claude init --force",
            "claude init --skip-git",
            "claude init --with-examples",
        ]
    }
}

/// Project type detected during initialization
#[derive(Debug, Clone, Copy)]
enum ProjectType {
    Rust,
    JavaScript,
    Python,
    Go,
    Java,
    Generic,
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectType::Rust => write!(f, "rust"),
            ProjectType::JavaScript => write!(f, "javascript"),
            ProjectType::Python => write!(f, "python"),
            ProjectType::Go => write!(f, "go"),
            ProjectType::Java => write!(f, "java"),
            ProjectType::Generic => write!(f, "generic"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    
    #[test]
    fn test_init_command_with_clap() {
        let cmd = InitCommand::try_parse_from(&["init", "--force"]).unwrap();
        assert!(cmd.force);
    }
    
    #[test]
    fn test_init_command_defaults() {
        let command = InitCommand::new();
        
        assert!(!command.force);
        assert!(!command.skip_git);
        assert!(!command.with_examples);
    }
}

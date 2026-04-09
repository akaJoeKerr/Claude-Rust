//! Skills command for managing skills
//!
//! Skills are on-demand capabilities that Claude can use for specific tasks.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::{Path, PathBuf};

/// Skills command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "skills", about = "Manage skills (on-demand capabilities)")]
pub struct SkillsCommand {
    /// Operation to perform
    #[clap(subcommand)]
    pub operation: SkillsOperation,

    /// List all available skills
    #[clap(short, long)]
    pub list: bool,

    /// Create a new skill
    #[clap(long)]
    pub create: Option<String>,

    /// Show skill details
    #[clap(short, long)]
    pub show: Option<String>,

    /// Remove a skill
    #[clap(short, long)]
    pub remove: Option<String>,
}

impl SkillsCommand {
    pub fn new() -> Self {
        Self {
            operation: SkillsOperation::List,
            list: false,
            create: None,
            show: None,
            remove: None,
        }
    }
}

#[derive(clap::Subcommand, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillsOperation {
    /// List all available skills
    List,
    /// Create a new skill
    Create,
    /// Show skill details
    Show,
    /// Remove a skill
    Remove,
    /// Refresh skill cache
    Refresh,
}

impl Default for SkillsCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for SkillsCommand {
    fn name(&self) -> &'static str {
        "skills"
    }

    fn description(&self) -> &'static str {
        "Manage available skills for on-demand capabilities"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        match self.operation {
            SkillsOperation::List | SkillsOperation::Refresh => {
                self.list_skills(ctx)
            }
            SkillsOperation::Create => {
                self.create_skill(ctx)
            }
            SkillsOperation::Show => {
                if let Some(ref skill_name) = self.show {
                    self.show_skill(ctx, skill_name)
                } else {
                    Ok(CommandResult::failed("Skill name required for show operation"))
                }
            }
            SkillsOperation::Remove => {
                if let Some(ref skill_name) = self.remove {
                    self.remove_skill(ctx, skill_name)
                } else {
                    Ok(CommandResult::failed("Skill name required for remove operation"))
                }
            }
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude skills --list",
            "claude skills create my-task",
            "claude skills show verify",
            "claude skills remove old-task",
            "claude skills refresh",
        ]
    }
}

impl SkillsCommand {
    fn list_skills(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let skills_dir = ctx.workspace.join(".claude/skills");

        if !skills_dir.exists() {
            return Ok(CommandResult::partial(
                "No skills directory found",
                vec![
                    "Skills directory location: ".to_string(),
                    format!("  {}", skills_dir.display()),
                    "Use 'claude skills create <name>' to create a skill".to_string(),
                ],
            ));
        }

        let mut skills = Vec::new();

        let entries = std::fs::read_dir(&skills_dir)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read skills directory: {}", e)))?;

        for entry in entries.flatten() {
            if let Ok(metadata) = entry.metadata() {
                if metadata.is_dir() {
                    let skill_name = entry.file_name().to_string_lossy().to_string();
                    let skill_file = entry.path().join("SKILL.md");

                    if skill_file.exists() {
                        let description = self.extract_skill_description(&skill_file);
                        skills.push((skill_name, description));
                    }
                }
            }
        }

        if skills.is_empty() {
            Ok(CommandResult::partial(
                "No skills found",
                vec![
                    format!("Skills directory: {}", skills_dir.display()),
                    "Use 'claude skills create <name>' to create a skill".to_string(),
                ],
            ))
        } else {
            let mut sections: Vec<String> = Vec::new();
            sections.push("Available Skills:".to_string());
            sections.push(String::new());

            for (name, description) in skills {
                sections.push(format!("  {} - {}", name, description));
            }

            sections.push(String::new());
            sections.push("Use 'claude skills show <name>' for details.".to_string());

            Ok(CommandResult::success(sections.join("\n")))
        }
    }

    fn create_skill(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        // Handle both subcommand and flag
        let skill_name = if let Some(ref name) = self.create {
            name.clone()
        } else {
            return Err(CommandError::Validation("Skill name required".to_string()));
        };

        // Validate skill name
        if skill_name.is_empty() || skill_name.len() > 50 {
            return Err(CommandError::Validation(
                "Skill name must be 1-50 characters".to_string()
            ));
        }

        if !skill_name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return Err(CommandError::Validation(
                "Skill name can only contain alphanumeric characters, hyphens, and underscores".to_string()
            ));
        }

        let skills_dir = ctx.workspace.join(".claude/skills");
        let skill_dir = skills_dir.join(&skill_name);
        let skill_file = skill_dir.join("SKILL.md");

        // Create skill template
        std::fs::create_dir_all(&skill_dir)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to create skill directory: {}", e)))?;

        let template = format!(
r#"---
name: {}
description: <What this skill does and when to use it>
---

<Instructions for Claude>

## Usage

Invoke this skill by using:
- You: `/{}`
- Claude: Use the {} skill to [specific task]

## Tips
- Keep instructions concise and action-oriented
- Specify exactly what Claude should do
- Include any context or constraints needed
"#,
            skill_name, skill_name, skill_name
        );

        if skill_file.exists() {
            return Ok(CommandResult::partial(
                format!("Skill '{}' already exists", skill_name),
                vec![
                    format!("Existing file: {}", skill_file.display()),
                    "Use the existing skill or remove it first with: claude skills remove <name>".to_string(),
                ],
            ));
        }

        std::fs::write(&skill_file, template)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to create skill file: {}", e)))?;

        Ok(CommandResult::success_with_data(
            format!("Created skill at: {}", skill_file.display()),
            serde_json::json!({
                "skill_name": skill_name,
                "skill_file": skill_file.display().to_string(),
            }),
        ))
    }

    fn show_skill(&self, ctx: &CommandContext, skill_name: &str) -> Result<CommandResult, CommandError> {
        let skills_dir = ctx.workspace.join(".claude/skills");
        let skill_file = skills_dir.join(skill_name).join("SKILL.md");

        if !skill_file.exists() {
            return Ok(CommandResult::failed(format!("Skill not found: {}", skill_name)));
        }

        let content = std::fs::read_to_string(&skill_file)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to read skill file: {}", e)))?;

        Ok(CommandResult::success_with_data(
            content,
            serde_json::json!({
                "skill_name": skill_name,
                "skill_file": skill_file.display().to_string(),
            }),
        ))
    }

    fn remove_skill(&self, ctx: &CommandContext, skill_name: &str) -> Result<CommandResult, CommandError> {
        let skills_dir = ctx.workspace.join(".claude/skills");
        let skill_dir = skills_dir.join(skill_name);

        if !skill_dir.exists() {
            return Ok(CommandResult::failed(format!("Skill not found: {}", skill_name)));
        }

        std::fs::remove_dir_all(&skill_dir)
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to remove skill: {}", e)))?;

        Ok(CommandResult::success(format!("Removed skill: {}", skill_name)))
    }

    fn extract_skill_description(&self, skill_file: &Path) -> String {
        match std::fs::read_to_string(skill_file) {
            Ok(content) => {
                // Extract description from content
                for line in content.lines() {
                    if line.starts_with("description:") {
                        return line
                            .replacen("description:", "", 1)
                            .trim()
                            .to_string();
                    }
                }
                "<no description>".to_string()
            }
            Err(_) => "<unreadable>".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skills_operation_display() {
        assert_eq!(format!("{:?}", SkillsOperation::List), "List");
        assert_eq!(format!("{:?}", SkillsOperation::Create), "Create");
        assert_eq!(format!("{:?}", SkillsOperation::Show), "Show");
        assert_eq!(format!("{:?}", SkillsOperation::Remove), "Remove");
        assert_eq!(format!("{:?}", SkillsOperation::Refresh), "Refresh");
    }

    #[test]
    fn test_skills_command_defaults() {
        let cmd = SkillsCommand::new();
        assert!(!cmd.list);
    }
}

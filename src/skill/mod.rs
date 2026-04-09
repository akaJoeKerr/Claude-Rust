//! Skill system - dynamic skill discovery and loading
//!
//! Learning from OpenCode src/skill/ and Claude Code SkillTool

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub tools: Vec<String>,
    pub metadata: SkillMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMetadata {
    pub version: Option<String>,
    pub author: Option<String>,
    pub tags: Vec<String>,
}

pub struct SkillDiscovery {
    skill_dirs: Vec<PathBuf>,
}

impl SkillDiscovery {
    pub fn new() -> Self {
        let mut dirs = Vec::new();

        // Add default skill directories
        if let Some(config_dir) = dirs::config_dir() {
            dirs.push(config_dir.join("claude-rs").join("skills"));
        }
        dirs.push(PathBuf::from(".claude-rs/skills"));
        dirs.push(PathBuf::from(".opencode/skills"));

        Self { skill_dirs: dirs }
    }

    pub fn with_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.skill_dirs.extend(dirs);
        self
    }

    /// Discover all skills in configured directories
    pub async fn discover(&self) -> Result<Vec<Skill>> {
        let mut skills = Vec::new();

        for dir in &self.skill_dirs {
            if dir.exists() && dir.is_dir() {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            if let Some(skill) = self.load_skill(&path).await {
                                skills.push(skill);
                            }
                        }
                    }
                }
            }
        }

        Ok(skills)
    }

    /// Load a single skill from a directory
    async fn load_skill(&self, dir: &PathBuf) -> Option<Skill> {
        let name = dir.file_name()?.to_str()?.to_string();

        // Try to load skill.md as description/system_prompt
        let md_path = dir.join("skill.md");
        let description = if md_path.exists() {
            fs::read_to_string(&md_path).ok()?
        } else {
            format!("Skill: {}", name)
        };

        // Try to load skill.json for metadata
        let json_path = dir.join("skill.json");
        let metadata = if json_path.exists() {
            serde_json::from_str::<SkillMetadata>(&fs::read_to_string(&json_path).ok()?).ok()
                .unwrap_or_else(|| SkillMetadata {
                    version: None,
                    author: None,
                    tags: vec![],
                })
        } else {
            SkillMetadata { version: None, author: None, tags: vec![] }
        };

        // Try to load tools.json for allowed tools
        let tools_path = dir.join("tools.json");
        let tools = if tools_path.exists() {
            serde_json::from_str::<Vec<String>>(&fs::read_to_string(&tools_path).ok()?).ok()
                .unwrap_or_default()
        } else {
            vec![]
        };

        Some(Skill {
            name,
            description: description.chars().take(200).collect(),
            system_prompt: description,
            tools,
            metadata,
        })
    }

    /// Get skill by name
    pub async fn get(&self, name: &str) -> Option<Skill> {
        self.discover().await.ok()?.into_iter().find(|s| s.name == name)
    }
}

impl Default for SkillDiscovery {
    fn default() -> Self {
        Self::new()
    }
}

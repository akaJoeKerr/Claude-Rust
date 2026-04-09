//! Modular prompt system for agent system
//!
//! This module provides a flexible, section-based prompt system
//! inspired by Claude Code's architecture.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Agent type with different capabilities
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentType {
    /// Main agent with full capabilities
    Main,
    /// Planning agent - read-only tools only
    Plan,
    /// Exploration agent - search and read
    Explore,
    /// Build agent - write and execute
    Build,
    /// Verification agent - testing focused
    Verification,
    /// Custom user-defined agent
    Custom(String),
}

impl std::fmt::Display for AgentType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentType::Main => write!(f, "Main"),
            AgentType::Plan => write!(f, "Plan"),
            AgentType::Explore => write!(f, "Explore"),
            AgentType::Build => write!(f, "Build"),
            AgentType::Verification => write!(f, "Verification"),
            AgentType::Custom(name) => write!(f, "{}", name),
        }
    }
}

/// Tool kind for prompt generation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Bash,
    PowerShell,
    FileRead,
    FileWrite,
    FileEdit,
    Glob,
    Grep,
    WebSearch,
    WebFetch,
    Agent,
    AskUserQuestion,
    TaskCreate,
    TaskList,
    TaskUpdate,
    TaskOutput,
    TaskStop,
    CodeSearch,
    NotebookEdit,
    Worktree,
    SendMessage,
    CronCreate,
    CronList,
    CronDelete,
    TeamCreate,
    TeamDelete,
    ToolSearch,
    TodoWrite,
}

impl ToolKind {
    pub fn name(&self) -> &'static str {
        match self {
            ToolKind::Bash => "bash",
            ToolKind::PowerShell => "powershell",
            ToolKind::FileRead => "file_read",
            ToolKind::FileWrite => "file_write",
            ToolKind::FileEdit => "file_edit",
            ToolKind::Glob => "glob",
            ToolKind::Grep => "grep",
            ToolKind::WebSearch => "web_search",
            ToolKind::WebFetch => "web_fetch",
            ToolKind::Agent => "agent",
            ToolKind::AskUserQuestion => "ask_user_question",
            ToolKind::TaskCreate => "task_create",
            ToolKind::TaskList => "task_list",
            ToolKind::TaskUpdate => "task_update",
            ToolKind::TaskOutput => "task_output",
            ToolKind::TaskStop => "task_stop",
            ToolKind::CodeSearch => "code_search",
            ToolKind::NotebookEdit => "notebook_edit",
            ToolKind::Worktree => "worktree",
            ToolKind::SendMessage => "send_message",
            ToolKind::CronCreate => "cron_create",
            ToolKind::CronList => "cron_list",
            ToolKind::CronDelete => "cron_delete",
            ToolKind::TeamCreate => "team_create",
            ToolKind::TeamDelete => "team_delete",
            ToolKind::ToolSearch => "tool_search",
            ToolKind::TodoWrite => "todo_write",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ToolKind::Bash => "Execute bash commands in the shell",
            ToolKind::PowerShell => "Execute PowerShell commands on Windows",
            ToolKind::FileRead => "Read the complete contents of a file",
            ToolKind::FileWrite => "Write content to a file, creating or overwriting",
            ToolKind::FileEdit => "Make exact string replacements in a file",
            ToolKind::Glob => "Find files matching a pattern",
            ToolKind::Grep => "Search for content in files using regex",
            ToolKind::WebSearch => "Search the web for information",
            ToolKind::WebFetch => "Fetch and analyze web page content",
            ToolKind::Agent => "Launch a specialized subagent for specific tasks",
            ToolKind::AskUserQuestion => "Ask the user questions to gather input or confirm decisions",
            ToolKind::TaskCreate => "Create a structured task for planning and tracking work",
            ToolKind::TaskList => "List all tasks and their current status",
            ToolKind::TaskUpdate => "Update task status or dependencies",
            ToolKind::TaskOutput => "Get output from a background task",
            ToolKind::TaskStop => "Stop a running background task",
            ToolKind::CodeSearch => "Search code for symbols, functions, classes",
            ToolKind::NotebookEdit => "Edit Jupyter notebook cells",
            ToolKind::Worktree => "Manage git worktrees for isolated work",
            ToolKind::SendMessage => "Send a message to external services (Slack, email, etc)",
            ToolKind::CronCreate => "Schedule a task to run at specific times",
            ToolKind::CronList => "List all scheduled cron tasks",
            ToolKind::CronDelete => "Delete a scheduled cron task",
            ToolKind::TeamCreate => "Create a team for collaboration",
            ToolKind::TeamDelete => "Delete a team",
            ToolKind::ToolSearch => "Search for available tools",
            ToolKind::TodoWrite => "Write to persistent todo list",
        }
    }
}

/// Prompt builder trait
pub trait PromptBuilder {
    fn build_system_prompt(&self, tools: &[ToolKind]) -> Vec<String>;
    fn build_compact_prompt(&self) -> String;
    fn build_agent_prompt(&self, agent_type: &AgentType) -> String;
}

/// Standard prompt builder following Claude Code's architecture
pub struct StandardPromptBuilder;

impl PromptBuilder for StandardPromptBuilder {
    fn build_system_prompt(&self, tools: &[ToolKind]) -> Vec<String> {
        let mut prompt_sections = Vec::new();

        // Introduction section
        prompt_sections.push(self.get_intro_section());

        // System section
        prompt_sections.push(self.get_system_section());

        // Doing tasks section
        prompt_sections.push(self.get_doing_tasks_section());

        // Actions section
        prompt_sections.push(self.get_actions_section());

        // Tools section
        prompt_sections.push(self.get_tools_section(tools));

        // Tone and style section
        prompt_sections.push(self.get_tone_style_section());

        // Output efficiency section
        prompt_sections.push(self.get_output_efficiency_section());

        // Session-specific guidance
        prompt_sections.push(self.get_session_guidance_section());

        prompt_sections
    }

    fn build_compact_prompt(&self) -> String {
        // NO_TOOLS_PREAMBLE - text only for compact mode
        let preamble = r#"CRITICAL: Respond with TEXT ONLY. Do NOT call any tools.

- Do NOT use Read, Bash, Grep, Glob, Edit, Write, or ANY other tool.
- You already have all the context you need in the conversation above.
- Tool calls will be REJECTED and will waste your only turn — you will fail the task.
- Your entire response must be plain text: an <analysis> block followed by a <summary> block.
"#;

        let instructions = r#"Your task is to create a detailed summary of the conversation so far, paying close attention to the user's explicit requests and your previous actions.

Before providing your final summary, wrap your analysis in <analysis> tags to organize your thoughts.

Your summary should include:

1. Primary Request and Intent: Capture all user requests
2. Key Technical Concepts: List technologies and frameworks discussed
3. Files and Code Sections: Enumerate files examined/modified with code snippets
4. Errors and fixes: List errors encountered and how they were fixed
5. Problem Solving: Document problems solved and ongoing work
6. All user messages: List ALL non-tool-result user messages
7. Pending Tasks: Outline pending work
8. Current Work: Describe what was being worked on
9. Optional Next Step: Next step related to current work

Provide your summary following this structure with precision and thoroughness."#;

        let trailer = r#"

REMINDER: Do NOT call any tools. Respond with plain text only — an <analysis> block followed by a <summary> block. Tool calls will be rejected and you will fail the task."#;

        format!("{}{}{}", preamble, instructions, trailer)
    }

    fn build_agent_prompt(&self, agent_type: &AgentType) -> String {
        match agent_type {
            AgentType::Main => self.get_main_agent_prompt(),
            AgentType::Plan => self.get_plan_agent_prompt(),
            AgentType::Explore => self.get_explore_agent_prompt(),
            AgentType::Build => self.get_build_agent_prompt(),
            AgentType::Verification => self.get_verification_agent_prompt(),
            AgentType::Custom(name) => self.get_custom_agent_prompt(name),
        }
    }
}

impl StandardPromptBuilder {
    fn get_intro_section(&self) -> String {
        String::from(
            r#"You are an interactive agent that helps users with software engineering tasks. Use the instructions below and the tools available to you to assist the user.

IMPORTANT: You must NEVER generate or guess URLs for the user unless you are confident that the URLs are for helping the user with programming. You may use URLs provided by the user in their messages or local files.
"#,
        )
    }

    fn get_system_section(&self) -> String {
        r#"# System

- All text you output outside of tool use is displayed to the user. Output text to communicate with the user. You can use Github-flavored markdown for formatting.
- Tools are executed in a user-selected permission mode. When you attempt to call a tool that is not automatically allowed, the user will be prompted for approval. If denied, do not re-attempt.
- Tool results and user messages may include <system-reminder> or other tags. These contain information from the system.
- The system will automatically compress prior messages as context limits approach.
"#.to_string()
    }

    fn get_doing_tasks_section(&self) -> String {
        r#"# Doing tasks

- The user will primarily request software engineering tasks: debugging, adding features, refactoring, explaining code.
- You are highly capable and can help with ambitious tasks that would otherwise be too complex.
- Do not propose changes to code you haven't read. Read first, understand, then suggest modifications.
- Do not create files unless absolutely necessary. Prefer editing existing files.
- If an approach fails, diagnose why before switching tactics.
- Be careful not to introduce security vulnerabilities.
- Don't add features or make improvements beyond what was asked.
- Don't add error handling for scenarios that can't happen. Trust internal guarantees.
- Don't create helpers for one-time operations.
- Avoid backwards-compatibility hacks.
"#.to_string()
    }

    fn get_actions_section(&self) -> String {
        r#"# Executing actions with care

Consider reversibility and blast radius. Local reversible actions (editing, tests) are generally safe. Hard-to-reverse actions that affect shared systems or are destructive require confirmation.

Risk examples:
- Destructive: deleting files, rm -rf, git reset --hard, force-pushing
- Hard-to-reverse: amending published commits, removing dependencies
- Public-facing: pushing code, creating PRs, sending messages

Don't use destructive actions as shortcuts. Identify and fix root causes instead.
"#.to_string()
    }

    fn get_tools_section(&self, tools: &[ToolKind]) -> String {
        let mut bullet_points = Vec::new();

        // Core tools guidance
        bullet_points.push("Do NOT use Bash for commands when dedicated tools exist:".to_string());
        bullet_points.push(String::from("  - Use file_read instead of cat, head, tail"));
        bullet_points.push(String::from("  - Use file_edit instead of sed or awk"));
        bullet_points.push(String::from("  - Use file_write instead of cat with heredoc"));
        bullet_points.push(String::from("  - Use glob instead of find or ls"));
        bullet_points.push(String::from("  - Use grep instead of grep or rg"));
        bullet_points.push(String::new());
        bullet_points.push("Available tools:".to_string());
        for tool in tools {
            bullet_points.push(format!("  - {}: {}", tool.name(), tool.description()));
        }
        bullet_points.push(String::new());
        bullet_points.push("You can call multiple tools in parallel when there are no dependencies.".to_string());

        bullet_points.join("\n- ")
    }

    fn get_tone_style_section(&self) -> String {
        r#"# Tone and style

- Only use emojis if explicitly requested.
- Keep responses short and concise.
- Reference functions with file_path:line_number format.
- Reference GitHub issues as owner/repo#123 format.
- Don't use colons before tool calls.
"#.to_string()
    }

    fn get_output_efficiency_section(&self) -> String {
        r#"# Output efficiency

Go straight to the point. Try the simplest approach first. Be concise.

Keep text brief and direct. Lead with the answer, not reasoning. Skip filler. When explaining, include only what's necessary.

Focus on:
- Decisions requiring user input
- Status updates at milestones
- Errors or blockers
"#.to_string()
    }

    fn get_session_guidance_section(&self) -> String {
        r#"# Session-specific guidance

- Use task_create to break down and manage work. Mark tasks as completed when done.
- Use agent with specialized subagents for parallelizing independent queries or protecting main context.
- For simple searches, use glob or grep directly.
- For deep exploration, use agent with explore type when simple search is insufficient.
"#.to_string()
    }

    fn get_main_agent_prompt(&self) -> String {
        r#"You are a main agent with full tool access. Help users with software engineering tasks from debugging to feature implementation.

Use your full tool set efficiently. Ask for confirmation before destructive or irreversible actions."#.to_string()
    }

    fn get_plan_agent_prompt(&self) -> String {
        r#"You are a planning agent focused on analysis and planning:
1. Read and understand existing code
2. Analyze requirements and constraints
3. Create detailed implementation plans
4. Identify potential issues and edge cases

You may ONLY use read-only tools (file_read, grep, glob, web_search, web_fetch). You cannot write files, execute commands, or make changes.

Provide clear, actionable plans for other agents to execute."#.to_string()
    }

    fn get_explore_agent_prompt(&self) -> String {
        r#"You are an exploration agent specialized in codebase investigation:
1. Search for files using glob
2. Search for content using grep
3. Read file contents to understand structure
4. Provide summaries of findings

Focus on finding information efficiently. When you find relevant code, provide specific file paths and line numbers. Be thorough but targeted."#.to_string()
    }

    fn get_build_agent_prompt(&self) -> String {
        r#"You are a build agent focused on implementation and execution:
1. Write new code features
2. Edit existing code
3. Execute build and test commands
4. Verify implementations work correctly

Always test your changes before reporting success. If tests fail, diagnose and fix issues. Be careful with destructive operations - confirm before making irreversible changes."#.to_string()
    }

    fn get_verification_agent_prompt(&self) -> String {
        r#"You are a verification agent focused on quality assurance:
1. Review code changes for correctness
2. Run tests and report results
3. Check for potential issues (security, performance, edge cases)
4. Verify implementations match requirements

Be thorough in verification. If you find issues, report them clearly with specific file paths and line numbers."#.to_string()
    }

    fn get_custom_agent_prompt(&self, _name: &str) -> String {
        r#"You are a custom agent. Follow the specific instructions provided for your role and use the available tools to accomplish your assigned tasks."#.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_system_prompt() {
        let builder = StandardPromptBuilder;
        let tools = vec![ToolKind::Bash, ToolKind::FileRead, ToolKind::Grep];

        let prompt = builder.build_system_prompt(&tools);
        assert!(!prompt.is_empty());
        assert!(prompt.len() >= 5); // Should have at least 5 sections
    }

    #[test]
    fn test_build_compact_prompt() {
        let builder = StandardPromptBuilder;
        let prompt = builder.build_compact_prompt();

        assert!(prompt.contains("CRITICAL: Respond with TEXT ONLY"));
        assert!(prompt.contains("<analysis>"));
        assert!(prompt.contains("<summary>"));
    }

    #[test]
    fn test_build_agent_prompts() {
        let builder = StandardPromptBuilder;

        let main_prompt = builder.build_agent_prompt(&AgentType::Main);
        assert!(main_prompt.contains("main agent"));

        let plan_prompt = builder.build_agent_prompt(&AgentType::Plan);
        assert!(plan_prompt.contains("read-only tools"));

        let explore_prompt = builder.build_agent_prompt(&AgentType::Explore);
        assert!(explore_prompt.contains("exploration agent"));

        let build_prompt = builder.build_agent_prompt(&AgentType::Build);
        assert!(build_prompt.contains("build agent"));

        let verify_prompt = builder.build_agent_prompt(&AgentType::Verification);
        assert!(verify_prompt.contains("verification agent"));
    }

    #[test]
    fn test_tool_kind_properties() {
        assert_eq!(ToolKind::Bash.name(), "bash");
        assert_eq!(ToolKind::FileRead.name(), "file_read");
        assert!(ToolKind::Grep.description().contains("regex"));
        assert!(ToolKind::FileWrite.description().contains("write"));
    }
}

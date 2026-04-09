// CLI Commands Entry Point
// This file provides the command system interface

use std::path::PathBuf;

pub fn find_git_repo() -> Option<PathBuf> {
    let mut path = std::env::current_dir().ok()?;
    while path.pop() {
        if path.join(".git").exists() {
            return Some(path);
        }
    }
    None
}

pub fn handle_command_wrapper(args: Vec<String>) -> anyhow::Result<()> {
    use crate::command::{Command, CommandContext};
    use crate::commands::{init, version, commit, review, brief, advisor};
    use std::path::PathBuf;
    
    // Simple command parsing
    if args.len() < 2 {
        return Ok(()); // No command
    }
    
    let cmd = &args[1];
    let mut cmd_args = args[2..].to_vec();
    
    let git_repo = find_git_repo();
    let ctx = CommandContext {
        git_repo_path: git_repo,
        auto_confirm: false,
        dry_run: false,
    };
    
    let runtime = tokio::runtime::Runtime::new()?;
    
    match cmd.as_str() {
        "init" => {
            let command = init::InitCommand::new();
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        "version" => {
            let command = version::VersionCommand::new();
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        "commit" => {
            let mut command = commit::CommitCommand::new();
            if cmd_args.contains(&"--dry-run".to_string()) {
                command = command.dry_run();
            }
            if cmd_args.contains(&"--all".to_string()) {
                command = command.all();
            }
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        "review" => {
            let mut command = review::ReviewCommand::new();
            if cmd_args.contains(&"--detailed".to_string()) {
                command = command.detailed();
            }
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        "brief" => {
            let mut command = brief::BriefCommand::new();
            if cmd_args.contains(&"--stats".to_string()) {
                command = command.show_stats();
            }
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        "advisor" => {
            let mut command = advisor::AdvisorCommand::new();
            if cmd_args.len() > 0 {
                command = command.topic(cmd_args.join(" "));
            }
            let result = runtime.block_on(command.execute(&ctx))?;
            println!("{}", result.get_message());
        }
        _ => {
            // Unknown command
        }
    }
    
    Ok(())
}

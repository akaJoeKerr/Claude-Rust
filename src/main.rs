mod api;
mod agent;
mod command;
mod commands;
mod coordinator;
mod permission;
mod permissions;
mod services;
mod skill;
mod plugin;
mod lsp;
mod prompts;
mod tasks;
mod tools;
mod tool_executor;
mod tool_display;
mod repl;
mod tui;
mod tui_tools;
mod tui_input;
mod permission_manager;
mod worktree;
mod retry;
mod tui_permission_dialog;
mod tool_retry_config;
mod custom_agents;
mod signal_handlers;
mod types;
mod ui;
mod web_ui;
mod workflow;
mod modern_ui;
mod cost_tracker;
mod history;
mod progress;
mod session;

use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;

use api::AnthropicClient;
use permissions::PermissionChecker;
use types::permission::PermissionMode;
use tools::ToolRegistry;
use repl::Repl;
use types::{message::Message, Config, ToolContext, DEFAULT_MAX_ITERATIONS};
use types::config::load_config;
use command::Command;

/// Joker - Terminal AI Assistant
#[derive(Parser, Debug)]
#[command(name = "joker")]
#[command(author = "Joker Contributors")]
#[command(version = "0.1.0")]
#[command(about = "Terminal AI assistant powered by Anthropic Claude (Phase 4)", long_about = None)]
#[command(disable_help_subcommand = true)]
struct Args {
    /// Subcommand to execute
    #[command(subcommand)]
    command: Option<Commands>,

    /// Start in interactive TUI mode
    #[arg(short, long)]
    interactive: bool,

    /// Run a single query and exit
    #[arg(short, long)]
    query: Option<String>,

    /// Permission mode
    #[arg(short, long)]
    mode: Option<String>,

    /// Working directory
    #[arg(short, long)]
    cwd: Option<PathBuf>,

    /// Enable retry on errors
    #[arg(short, long)]
    retry: bool,

    /// Cleanup agent worktrees on exit
    #[arg(short = 'C', long)]
    cleanup: bool,

    /// Enable modern interactive UI
    #[arg(short, long)]
    ui: bool,

    /// Enable web UI (like Ollama)
    #[arg(short = 'w', long)]
    web_ui: bool,

    /// Port for web UI
    #[arg(long)]
    port: Option<u16>,

    /// Load custom agents from config directory
    #[arg(long)]
    load_agents: bool,

    /// Create a new custom agent template
    #[arg(long)]
    create_agent: Option<String>,

    /// List all available agents
    #[arg(long)]
    list_agents: bool,
}

/// Available commands
#[derive(clap::Subcommand, Debug)]
enum Commands {
    /// Initialize a new Joker project
    Init(commands::init::InitCommand),

    /// Show version and system information
    Version(commands::version::VersionCommand),

    /// Create a commit with automatic message generation
    Commit(commands::commit::CommitCommand),

    /// Review code changes
    Review(commands::review::ReviewCommand),

    /// Show project overview
    Brief(commands::brief::BriefCommand),

    /// Get coding guidance
    Advisor(commands::advisor::AdvisorCommand),

    /// File operations (info, list, find, stats)
    File(commands::file::FileCommand),

    /// Show git status
    Status(commands::status::StatusCommand),

    /// Manage configuration
    Config(commands::config::ConfigCommand),

    /// Show git diff
    Diff(commands::diff::DiffCommand),

    /// Show help information
    Help(commands::help::HelpCommand),

    /// Manage skills
    Skills(commands::skills::SkillsCommand),

    /// Manage git branches
    Branch(commands::branch::BranchCommand),

    /// Clear conversation/cache/screen
    Clear(commands::clear::ClearCommand),

    /// Run system diagnostics
    Doctor(commands::doctor::DoctorCommand),

    /// Manage tasks
    Tasks(commands::tasks::TasksCommand),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .init();

    let args = Args::parse();

    // Handle commands
    if let Some(command) = args.command {
        return handle_command(command).await;
    }

    // Handle --list-agents flag
    if args.list_agents {
        return list_agents_cli().await;
    }

    // Handle --create-agent flag
    if let Some(name) = args.create_agent {
        let manager = custom_agents::AgentManager::new().await?;
        let path = manager.create_template(name).await?;
        println!("Created agent template at: {:?}", path);
        return Ok(());
    }

    // Load config
    let config = load_config()?;
    tracing::info!("Loaded config");

    // Parse permission mode
    let permission_mode = parse_permission_mode(args.mode.or_else(|| {
        config
            .permissions
            .mode
            .as_ref()
            .map(|s| s.clone())
    }));

    // Setup tool context
    let cwd = args.cwd.unwrap_or_else(|| std::env::current_dir().expect("Failed to get current directory"));
    let mut ctx = ToolContext::new(cwd, permission_mode);

    // Load permission rules from config
    if let Some(ask) = &config.permissions.always_ask {
        ctx.always_ask_rules = ask.clone();
    }
    if let Some(deny) = &config.permissions.always_deny {
        ctx.always_deny_rules = deny.clone();
    }

    // Initialize cost tracker
    let cost_tracker = Arc::new(cost_tracker::CostTracker::new(
        types::config::ensure_config_dir()?,
        0.000003,  // $0.003 per 1K input tokens (default Anthropic pricing)
        0.000015,  // $0.015 per 1K output tokens (default Anthropic pricing)
    )?);
    if let Err(e) = cost_tracker.load() {
        tracing::warn!("Failed to load cost tracker state: {}", e);
    }

    // Initialize history manager
    let history_manager = Arc::new(history::HistoryManager::new(
        ctx.cwd.clone(),
        types::config::ensure_config_dir()?,
        uuid::Uuid::new_v4().to_string(),
    )?);
    if let Err(e) = history_manager.load() {
        tracing::warn!("Failed to load history: {}", e);
    }

    // Initialize progress manager
    let progress_manager = Arc::new(progress::ProgressManager::new(50));

    // Initialize session manager
    let mut session_manager = session::SessionManager::new(
        types::config::ensure_config_dir()?
    )?;
    let session_id = session_manager.start_session(ctx.cwd.to_string_lossy().to_string())?;
    tracing::info!("Started session: {}", session_id);

    // Initialize components
    let api_client = AnthropicClient::new(&config)?;
    let mut tool_registry = ToolRegistry::new();
    tool_registry.register_core_tools();

    let permission_checker = PermissionChecker::new(permission_mode)
        .with_rules(
            config.permissions.always_deny.clone().unwrap_or_default(),
            config.permissions.always_ask.clone().unwrap_or_default(),
        );

    tracing::info!("Initialized: {} tools available", tool_registry.all_tools().len());

    // Setup signal handlers and cleanup
    let cleanup_state = signal_handlers::CleanupState::new(ctx.cwd.clone());
    if args.cleanup {
        cleanup_state.enable_worktree_cleanup();
    }
    if cfg!(unix) {
        let _ = signal_handlers::setup_signal_handlers(cleanup_state.clone());
    }

    // Load custom agents if requested
    if args.load_agents {
        tracing::info!("Loading custom agents...");
        // Agent loading happens in interactive mode when needed
    }

    // Run in appropriate mode
    if args.web_ui {
        run_web_ui_mode(std::sync::Arc::new(config.clone()), args.port).await?;
    } else if args.ui {
        run_modern_ui_mode(api_client, tool_registry, permission_checker, ctx, args.retry, std::sync::Arc::new(config.clone())).await?;
    } else if args.interactive {
        run_interactive_mode(
            api_client,
            tool_registry,
            permission_checker,
            ctx,
            args.retry,
            args.load_agents,
        )
        .await?;
    } else if let Some(query) = args.query {
        run_single_query(
            api_client,
            tool_registry,
            permission_checker,
            ctx,
            query,
            args.retry,
        )
        .await?;
    } else {
        // No mode specified, show selection
        show_startup_selection(
            api_client,
            tool_registry,
            permission_checker,
            ctx,
            config,
            args.retry,
            args.load_agents,
        ).await?;
    }

    Ok(())
}

async fn list_agents_cli() -> anyhow::Result<()> {
    let mut agent_manager = custom_agents::AgentManager::new().await?;

    println!("Available Agents:");
    println!();

    // List built-in agents
    println!("Built-in Agents:");
    for agent in agent_manager.list_agents() {
        if let Some(def) = agent_manager.get_agent(&agent) {
            println!("  {} - {}", agent, def.description);
        }
    }

    println!();
    println!("Custom agents directory: {:?}", agent_manager.agents_dir());

    Ok(())
}

async fn run_interactive_mode(
    api_client: AnthropicClient,
    tool_registry: ToolRegistry,
    permission_checker: PermissionChecker,
    ctx: ToolContext,
    enable_retry: bool,
    load_agents: bool,
) -> anyhow::Result<()> {
    println!("🃏 Joker - Terminal AI Assistant");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("权限模式: {}", ctx.permission_mode);
    println!("可用工具: {}", tool_registry.all_tools().len());
    if enable_retry {
        println!("重试: 启用");
    }
    if load_agents {
        println!("自定义代理: 启用");
    }
    println!();
    println!("输入你的消息 (输入 'quit' 或 'exit' 退出)\n");

    let mut messages: Vec<Message> = Vec::new();
    let mut agent_manager = custom_agents::AgentManager::new().await?;

    if load_agents {
        agent_manager.load_custom_agents().await?;
        let count = agent_manager.list_agents().len();
        println!("加载了 {} 个自定义代理", count);
        println!();
    }

    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n");

    let mut repl = Repl::new(api_client, tool_registry.clone(), permission_checker, ctx.clone())
        .with_max_iterations(DEFAULT_MAX_ITERATIONS)
        .with_auto_continue(true);

    repl.add_system_prompt();

    loop {
        // Read user input
        let input = read_line("🎩 你: ")?;

        if input.trim().is_empty() {
            continue;
        }

        let cmd = input.trim().to_lowercase();

        if cmd == "quit" || cmd == "exit" {
            println!("Goodbye!");
            break;
        }

        if cmd == "clear" {
            messages.clear();
            repl.add_system_prompt();
            println!("Conversation cleared.\n");
            continue;
        }

        if cmd == "help" {
            print_help();
            continue;
        }

        if cmd == "tools" {
            println!("Available tools:");
            for tool in tool_registry.all_tools() {
                println!("  - {} : {}", tool.name(), tool.description());
            }
            println!();
            continue;
        }

        if cmd == "worktrees" {
            list_worktrees(&ctx.cwd).await;
            continue;
        }

        if cmd == "agents" {
            list_agents_inline(&agent_manager);
            continue;
        }

        if cmd.starts_with("create-agent") {
            // Format: create-agent <name>
            let parts: Vec<&str> = input.splitn(2, ' ').collect();
            if parts.len() == 2 {
                let name = parts[1];
                match agent_manager.create_template(name).await {
                    Ok(path) => {
                        println!("Created agent template: {:?}", path);
                    }
                    Err(e) => {
                        eprintln!("Failed to create agent template: {}", e);
                    }
                }
            } else {
                println!("Usage: create-agent <agent-name>");
            }
            continue;
        }

        if cmd.starts_with("retry") {
            println!("Retry: {}", if enable_retry { "enabled" } else { "disabled" });
            continue;
        }

        // Add user message
        let user_msg = Message::user(&input);
        messages.push(user_msg.clone());
        println!();

        // Process with tool loop
        let result = match enable_retry {
            true => {
                // With retries
                let mut attempt = 0;
                loop {
                    attempt += 1;
                    match repl.process_message(messages.clone()).await {
                        Ok(r) => break Ok(r),
                        Err(e) if attempt < 3 => {
                            eprintln!("Attempt {} failed: {}, retrying...", attempt, e);
                            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
                        }
                        Err(e) => break Err(e),
                    }
                }
            }
            false => repl.process_message(messages.clone()).await,
        };

        let result = match result {
            Ok(r) => r,
            Err(e) => {
                eprintln!("Error: {}", e);
                continue;
            }
        };

        // Update messages with tool results
        messages = result.messages.clone();

        // Display assistant response
        if let Some(text) = &result.assistant_response {
            println!("Assistant: {}\n", text);
        }

        // Display tool summaries
        if !result.tool_results.is_empty() {
            println!("{}\n", repl.execution_summary(&result));
        }
    }

    Ok(())
}

async fn show_startup_selection(
    api_client: AnthropicClient,
    tool_registry: ToolRegistry,
    permission_checker: PermissionChecker,
    ctx: ToolContext,
    config: Config,
    enable_retry: bool,
    load_agents: bool,
) -> anyhow::Result<()> {
    use std::io::{self, Write};
    
    println!("╔════════════════════════════════════════╗");
    println!("║     🤖 Welcome to Claude.rs 🤖          ║");
    println!("╚════════════════════════════════════════╝");
    println!();
    println!("Select your mode:");
    println!("  [1] 🖥️  交互式 CLI 模式");
    println!("  [2] 🎨  现代化 UI 模式 (TUI)");
    println!("  [3] 🌐  Web UI 模式 (浏览器)");
    println!("  [4] ❌  退出");
    println!();
    print!("Please select [1-4]: ");
    io::stdout().flush()?;
    
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    
    let choice = input.trim();
    
    match choice {
        "1" => {
            run_interactive_mode(api_client, tool_registry, permission_checker, ctx, enable_retry, load_agents).await
        }
        "2" => {
            run_modern_ui_mode(api_client, tool_registry, permission_checker, ctx, enable_retry, std::sync::Arc::new(config)).await
        }
        "3" => {
            run_web_ui_mode(std::sync::Arc::new(config.clone()), None).await
        }
        "4" => {
            println!("Goodbye!");
            Ok(())
        }
        _ => {
            println!("Invalid choice. Defaulting to CLI mode...");
            run_interactive_mode(api_client, tool_registry, permission_checker, ctx, enable_retry, load_agents).await
        }
    }
}

async fn run_modern_ui_mode(
    api_client: AnthropicClient,
    tool_registry: ToolRegistry,
    permission_checker: PermissionChecker,
    ctx: ToolContext,
    enable_retry: bool,
    config: std::sync::Arc<Config>,
) -> anyhow::Result<()> {
    use std::sync::Arc;

    let config_arc = config.clone();

    // Get config path from executable directory
    let exe_path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let exe_dir = exe_path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let config_path = exe_dir.join("config.toml");
    let config_path = config_path.to_string_lossy().to_string();

    // Initialize modern UI
    let mut modern_ui = ui::ModernUI::new(config_arc.clone(), config_path.clone())?;
    
    // Check API key configuration and guide user
    let has_api_key = config.api.api_key.is_some() && config.api.api_key.as_ref().map(|k| !k.is_empty()).unwrap_or(false);
    
    if !has_api_key {
        println!("⚠️  API key not configured!");
        println!("   Please press [5] to configure your API key");
        modern_ui.add_message("system", "⚠️  API key not configured! Press [5] to set up.");
        modern_ui.add_message("system", "Or edit config.toml at:");
        modern_ui.add_message("system", &config_path);
        modern_ui.set_state(ui::UIState::ApiKeyEditor);
    } else {
        println!("🤖 Claude.rs Modern UI Mode");
        println!("Press Ctrl+Q to exit");
        println!("Use number keys 1-5 to switch views");
        println!("\nStarting interactive session...");
    }

    let mut repl = Repl::new(api_client, tool_registry.clone(), permission_checker, ctx.clone())
        .with_max_iterations(DEFAULT_MAX_ITERATIONS)
        .with_auto_continue(true);

    repl.add_system_prompt();

    // Add welcome message to UI
    modern_ui.add_message("assistant", "🃏 欢迎使用 Joker! 我是你的 AI 助手");
    modern_ui.add_message("assistant", "   我可以帮你:");
    modern_ui.add_message("assistant", "  • 执行命令 (bash)");
    modern_ui.add_message("assistant", "  • 读取/写入/编辑文件");
    modern_ui.add_message("assistant", "  • 搜索文件 (glob, grep)");
    modern_ui.add_message("assistant", "  • 以及更多工具");
    modern_ui.add_message("assistant", "");
    modern_ui.add_message("assistant", "在下方输入你的消息开始使用吧!");

    let mut messages: Vec<Message> = Vec::new();

    loop {
        // Handle input from UI
        if let Some(input) = modern_ui.run_interactive().await? {
            let cmd = input.trim().to_lowercase();

            if cmd == "quit" || cmd == "exit" {
                modern_ui.add_message("system", "Goodbye!");
                break;
            }

            if cmd == "clear" {
                messages.clear();
                repl.add_system_prompt();
                modern_ui.clear_workflow();
                continue;
            }

            modern_ui.add_message("user", &input);

            // Add user message
            let user_msg = Message::user(&input);
            messages.push(user_msg.clone());

            // Add workflow step
            modern_ui.add_workflow_step("API Request", "⏳", "0ms", "Sending to API...");

            // Process with tool loop
            let start = std::time::Instant::now();
            let result = repl.process_message(messages.clone()).await;
            let duration = format!("{}ms", start.elapsed().as_millis());

            match result {
                Ok(r) => {
                    // Update workflow
                    modern_ui.clear_workflow();
                    modern_ui.add_workflow_step("API Request", "✓", &duration, "Request completed successfully");

                    if !r.tool_results.is_empty() {
                        modern_ui.add_workflow_step(
                            "Tool Execution",
                            "✓",
                            &format!("{}ms", r.iterations_used * 100),
                            &format!("Executed {} tool(s)", r.tool_results.len())
                        );
                    }

                    // Update messages
                    messages = r.messages.clone();

                    // Display assistant response
                    if let Some(text) = &r.assistant_response {
                        modern_ui.add_message("assistant", text);
                    }
                }
                Err(e) => {
                    modern_ui.clear_workflow();
                    modern_ui.add_workflow_step("API Request", "✗", &duration, &format!("Error: {}", e));
                    modern_ui.add_message("system", &format!("Error: {}", e));
                }
            }
        }
    }

    Ok(())
}

async fn run_web_ui_mode(config: std::sync::Arc<Config>, port: Option<u16>) -> anyhow::Result<()> {
    let port = port.unwrap_or(8080);

    println!("🌐 启动 Joker Web UI...");
    println!("📱 在浏览器中打开: http://localhost:{}", port);
    println!("🛑 按 Ctrl+C 停止服务器");
    println!();

    let web_server = web_ui::WebUIServer::new(config.clone(), port);

     web_server.run().await?;

    Ok(())
}

async fn run_single_query(
    api_client: AnthropicClient,
    tool_registry: ToolRegistry,
    permission_checker: PermissionChecker,
    ctx: ToolContext,
    query: String,
    enable_retry: bool,
) -> anyhow::Result<()> {
    let mut messages = vec![Message::user(&query)];
    let mut repl = Repl::new(api_client, tool_registry, permission_checker, ctx);

    repl.add_system_prompt();

    let result = repl.process_message(messages.clone()).await?;

    if let Some(text) = &result.assistant_response {
        println!("{}", text);
    }

    if !result.tool_results.is_empty() {
        println!("\n{}", repl.execution_summary(&result));
    }

    Ok(())
}

fn list_agents_inline(agent_manager: &custom_agents::AgentManager) {
    println!("Available Agents:");
    for agent_name in agent_manager.list_agents() {
        if let Some(agent) = agent_manager.get_agent(&agent_name) {
            print!("  {} - {}", agent_name, agent.description);
            if !agent.tools.is_empty() {
                print!(" (tools: {})", agent.tools.join(", "));
            }
            if let Some(model) = &agent.model {
                print!(" [model: {}]", model);
            }
            println!();
        }
    }
    println!();
}

async fn list_worktrees(cwd: &PathBuf) {
    use worktree::WorktreeManager;

    let manager = WorktreeManager::new(cwd.clone());

    match manager.list_worktrees().await {
        Ok(worktrees) => {
            println!("Worktrees in: {:?}", cwd);
            for wt in &worktrees {
                println!("  {} -> {} ({})", wt.path.display(), wt.branch, wt.commit);
            }
            if worktrees.is_empty() {
                println!("  No worktrees found");
            }
        }
        Err(e) => {
            eprintln!("Failed to list worktrees: {}", e);
        }
    }
    println!();
}

fn read_line(prompt: &str) -> std::io::Result<String> {
    use std::io::{self, Write};

    print!("{}", prompt);
    io::stdout().flush()?;

    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_string())
}

fn parse_permission_mode(mode: Option<String>) -> PermissionMode {
    match mode.as_deref() {
        Some("ask") => PermissionMode::Ask,
        Some("accept-edits") => PermissionMode::AcceptEdits,
        Some("bypass") => {
            eprintln!("WARNING: Bypass mode disables all permission checks!");
            PermissionMode::Bypass
        }
        _ => PermissionMode::Default,
    }
}

fn print_help() {
    println!("Commands:");
    println!("  quit           - Exit the program");
    println!("  clear          - Clear conversation history");
    println!("  help           - Show this help message");
    println!("  tools          - List available tools");
    println!("  worktrees      - List git worktrees");
    println!("  agents         - List available agents");
    println!("  create-agent    - Create a new custom agent template");
    println!(" retry           - Show retry status");
    println!();
}

async fn handle_command(command: Commands) -> anyhow::Result<()> {
    use command::{CommandContext, CommandResult};

    let config = load_config()?;
    let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let ctx = CommandContext {
        workspace: workspace.clone(),
        git_repo_path: find_git_repo(&workspace),
        config: Arc::new(config),
        verbose: false,
        dry_run: false,
        auto_confirm: false,
    };

    let result = match command {
        Commands::Init(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Init command failed: {}", e)),
            }
        }
        Commands::Version(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Version command failed: {}", e)),
            }
        }
        Commands::Commit(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Commit command failed: {}", e)),
            }
        }
        Commands::Review(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Review command failed: {}", e)),
            }
        }
        Commands::Brief(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Brief command failed: {}", e)),
            }
        }
        Commands::Advisor(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Advisor command failed: {}", e)),
            }
        }
        Commands::File(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("File command failed: {}", e)),
            }
        }
        Commands::Status(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Status command failed: {}", e)),
            }
        }
        Commands::Config(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Config command failed: {}", e)),
            }
        }
        Commands::Diff(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Diff command failed: {}", e)),
            }
        }
        Commands::Help(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Help command failed: {}", e)),
            }
        }
        Commands::Skills(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Skills command failed: {}", e)),
            }
        }
        Commands::Branch(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Branch command failed: {}", e)),
            }
        }
        Commands::Clear(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Clear command failed: {}", e)),
            }
        }
        Commands::Doctor(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Doctor command failed: {}", e)),
            }
        }
        Commands::Tasks(cmd) => {
            let result = cmd.execute(&ctx).await;
            match result {
                Ok(r) => r,
                Err(e) => return Err(anyhow::anyhow!("Tasks command failed: {}", e)),
            }
        }
    };

    // Print result
    match result {
        CommandResult::Success { message, .. } => {
            println!("✓ {}", message);
        }
        CommandResult::Partial { message, warnings, .. } => {
            println!("ℹ {}", message);
            for warning in warnings {
                println!("  → {}", warning);
            }
        }
        CommandResult::Failed { error, suggestions } => {
            eprintln!("✗ {}", error);
            for suggestion in suggestions {
                println!("  → {}", suggestion);
            }
        }
    }

    Ok(())
}

fn find_git_repo(workspace: &PathBuf) -> Option<PathBuf> {
    let mut path = workspace.clone();
    while path.pop() {
        if path.join(".git").exists() {
            return Some(path);
        }
    }
    None
}

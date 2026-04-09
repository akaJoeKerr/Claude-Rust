//! Enhanced REPL with tool execution loop

use crate::api::AnthropicClient;
use crate::api::ApiResponse;
use crate::agent::{AgentCoordinator, AgentType};
use crate::permissions::PermissionChecker;
use crate::prompts::{PromptBuilder, StandardPromptBuilder, ToolKind};
use crate::tool_executor::{ToolCallResult, ToolExecutor};
use crate::tools::ToolRegistry;
use crate::types::{message::*, Tool as ToolTrait, ToolContext, DEFAULT_MAX_ITERATIONS};
use anyhow::{Context, Result};
use std::sync::Arc;
use serde_json;
use tracing::{debug, info, warn};

/// REPL with full tool execution loop
pub struct Repl {
    api_client: AnthropicClient,
    executor: ToolExecutor,
    ctx: ToolContext,
    max_iterations: usize,
    auto_continue: bool,
}

impl Repl {
    pub fn new(
        api_client: AnthropicClient,
        tool_registry: ToolRegistry,
        checker: PermissionChecker,
        ctx: ToolContext,
    ) -> Self {
        let executor = ToolExecutor::new(tool_registry, checker);
        Self {
            api_client,
            executor,
            ctx,
            max_iterations: DEFAULT_MAX_ITERATIONS,
            auto_continue: true,
        }
    }

    pub fn with_max_iterations(mut self, max: usize) -> Self {
        self.max_iterations = max;
        self
    }

    pub fn with_auto_continue(mut self, auto: bool) -> Self {
        self.auto_continue = auto;
        self
    }

    pub fn add_system_prompt(&mut self) {
        // System prompt is now included in process_message automatically
    }

    fn get_system_prompt(&self) -> String {
        let tools: Vec<Arc<dyn ToolTrait>> = self.executor.tool_registry().all_tools();
        let tool_info: Vec<String> = tools
            .iter()
            .map(|t| {
                let schema = t.input_schema();
                format!(
                    "{}: {}\n  Required parameters: {:?}",
                    t.name(),
                    t.description(),
                    schema
                )
            })
            .collect();

        format!(
            "You are Joker, an intelligent software engineering assistant. Your role is to help users with coding tasks, debugging, code analysis, and development work.\n\n\
            Available Tools:\n\n{}\n\n\
            IDENTITY: You are NOT a dialogue framework. You are a capable AI agent that can execute tools and complete real tasks. When given a task, you should:\n\
            1. Understand what needs to be done\n\
            2. Use appropriate tools to accomplish the task\n\
            3. Report what was done and the results\n\n\
            HOW TO USE TOOLS:\n\
            When you need to use a tool, respond in this exact format:\n\n\
            ##TOOL_CALL##\n\
            tool_name: <tool_name>\n\
            input: {{\n\
              \"parameter1\": \"value1\"\n\
            }}\n\
            ##END_TOOL##\n\n\
            CRITICAL PATH FORMATTING (Windows):\n\
            - Use ABSOLUTE Windows paths starting with C: or D:\n\
            - Use FORWARD SLASHES, never backslashes\n\
            - Format: C:/Users/Administrator/Desktop/file.txt\n\
            - WRONG: C:\\\\Users\\\\Desktop\\\\file.txt or ~/Desktop/file.txt\n\
            - Desktop path: C:/Users/Administrator/Desktop/\n\n\
            IMPORTANT - ALWAYS include ALL required parameters:\n\
            - For 'bash': command parameter is required (Windows: use 'dir', 'type', 'copy', etc.)\n\
            - For 'file_read': path parameter is required (use absolute paths like C:/Users/Administrator/file.txt)\n\
            - For 'file_write': path and contents parameters are required\n\
            - For 'glob': pattern parameter is required (e.g., **/*.rs or *.txt)\n\
            - For 'grep': pattern parameter is required, and optionally path\n\n\
            Examples:\n\
            ##TOOL_CALL##\n\
            tool_name: bash\n\
            input: {{\"command\": \"dir C:/Users/Administrator/Desktop\"}}\n\
            ##END_TOOL##\n\n\
            ##TOOL_CALL##\n\
            tool_name: file_read\n\
            input: {{\"path\": \"C:/Users/Administrator/Desktop/file.txt\"}}\n\
            ##END_TOOL##\n\n\
            ##TOOL_CALL##\n\
            tool_name: file_write\n\
            input: {{\"path\": \"C:/Users/Administrator/Desktop/test.txt\", \"contents\": \"Hello World\"}}\n\
            ##END_TOOL##\n\n\
            ##TOOL_CALL##\n\
            tool_name: glob\n\
            input: {{\"pattern\": \"**/*.toml\"}}\n\
            ##END_TOOL##\n\n\
            After tools execute, analyze the results and respond helpfully. Be concise and direct.",
            tool_info.join("\n\n")
        )
    }

    /// Parse tool calls from text response
    fn parse_tool_calls_from_text(&self, text: &str) -> Vec<(String, serde_json::Value)> {
        let mut tools = Vec::new();

        let start_marker = "##TOOL_CALL##";
        let end_marker = "##END_TOOL##";

        let mut lines: Vec<&str> = text.lines().collect();
        let mut i = 0;

        debug!("Parsing tool calls from text");
        debug!("Text to parse:\n{}", text);

        while i < lines.len() {
            if lines[i].contains(start_marker) {
                i += 1;
                let mut tool_name: Option<String> = None;
                let mut input_part = String::new();
                let mut in_input = false;

                while i < lines.len() && !lines[i].contains(end_marker) {
                    let line = lines[i].trim();
                    debug!("Parsing line: '{}'", line);

                    // Handle "tool_name:" format
                    if line.starts_with("tool_name:") {
                        tool_name = Some(line.replace("tool_name:", "").trim().to_string());
                        debug!("Found tool_name: {:?}", tool_name);
                    } else if line.starts_with("input:") {
                        in_input = true;
                        // Extract everything after "input:"
                        let input_part_str = line[6..].trim(); // Skip "input:" prefix
                        if !input_part_str.is_empty() {
                            input_part.push_str(input_part_str);
                        }
                        debug!("Starting input parsing with: '{}'", input_part_str);
                    } else if line.ends_with(':') && !in_input && tool_name.is_none() {
                        // Format like "bash:" or "file_write:" - tool name followed by colon
                        let tool_part = &line[..line.len() - 1]; // Remove trailing colon
                        tool_name = Some(tool_part.trim().to_string());
                        debug!("Found tool_name from '<name>:' format: {:?}", tool_name);
                    } else if line.contains(':') && !in_input {
                        // Check if this is input: starting on same line or something else
                        if let Some(colon_idx) = line.find(':') {
                            let prefix = &line[..colon_idx];
                            let suffix = line[colon_idx + 1..].trim();

                            if prefix == "input" {
                                in_input = true;
                                input_part.push_str(suffix);
                                debug!("Found 'input:' in line, parsing: '{}'", suffix);
                            } else if tool_name.is_none() {
                                // Could be tool_name followed by colon
                                tool_name = Some(prefix.trim().to_string());
                                if !suffix.is_empty() {
                                    input_part = suffix.to_string();
                                    in_input = true;
                                    debug!("Parsed tool: {} with immediate input: {}", prefix, suffix);
                                }
                            }
                        }
                    } else if in_input {
                        // Continue building JSON
                        if input_part.is_empty() {
                            input_part.push_str(line);
                        } else {
                            input_part.push_str("\n");
                            input_part.push_str(line);
                        }
                        debug!("Appending to input (line {}): '{}'", line.len(), line);
                    } else if !line.is_empty() && tool_name.is_some() && !in_input {
                        // We have a tool name but haven't seen input:
                        // This could be the start of input without "input:" prefix
                        in_input = true;
                        input_part.push_str(line);
                        debug!("Starting input without 'input:' prefix: '{}'", line);
                    }
                    i += 1;
                }

                debug!("Final tool_name: {:?}, input_part: '{}'", tool_name, input_part);

                if let Some(name) = tool_name {
                    // If we didn't parse any input but we have parameters, use empty JSON object
                    let json_value = if input_part.is_empty() {
                        debug!("No input parsed, using empty JSON object");
                        serde_json::Value::Object(serde_json::Map::new())
                    } else {
                        // Try to parse as JSON
                        match serde_json::from_str::<serde_json::Value>(&input_part) {
                            Ok(v) => {
                                debug!("Successfully parsed as JSON");
                                v
                            },
                            Err(_) => {
                                // If not JSON, try to create a simple command object
                                debug!("Not valid JSON, trying to create command object");
                                serde_json::json!({ "command": input_part })
                            }
                        }
                    };
                    tools.push((name.clone(), json_value.clone()));
                    debug!("Added tool: {} with input: {}", name, json_value);
                }
            }
            i += 1;
        }

        debug!("Total tools parsed: {}", tools.len());
        tools
    }

    /// Process a user message with full tool loop
    pub async fn process_message(&mut self, messages: Vec<Message>) -> Result<ReplResult> {
        // Ensure we have system prompt
        let mut current_messages = if messages.is_empty() || messages[0].role != Role::System {
            let system_prompt = self.get_system_prompt();
            let mut msgs = vec![Message::system(&system_prompt)];
            msgs.extend(messages);
            msgs
        } else {
            messages
        };

        let mut iteration = 0;
        let mut all_tool_results = Vec::new();
        let mut final_assistant_response = None;
        let mut iteration_count = 1;

        loop {
            if iteration >= self.max_iterations {
                warn!("Reached max iterations ({}), stopping tool loop", self.max_iterations);
                break;
            }

            info!("Iteration {}/{}", iteration + 1, self.max_iterations);

            // Send to API
            let response = self
                .api_client
                .send_message(current_messages.clone())
                .await
                .context("API request failed")?;

            debug!("API response received");

            // Extract assistant response
            let text_content = response.text_content();
            let tool_uses = response.tool_uses();

            // Try to parse tool calls from text if API doesn't return them directly
            let parsed_tools: Vec<(String, serde_json::Value)> = if let Some(text) = &text_content {
                self.parse_tool_calls_from_text(text)
            } else {
                Vec::new()
            };

            // If there's text and no tools, this is the final response
            if let Some(text) = text_content {
                if !text.is_empty() && tool_uses.is_empty() && parsed_tools.is_empty() {
                    debug!("Assistant response with text (final): {}", text);
                    final_assistant_response = Some(text.clone());
                    current_messages.push(Message::assistant(&text));
                    break;
                }
            }

            // If assistant made tool calls, execute them
            let tools_to_execute: Vec<(String, String, serde_json::Value)> = if !tool_uses.is_empty() {
                tool_uses
            } else if !parsed_tools.is_empty() {
                info!("Parsed {} tool calls from text response", parsed_tools.len());
                // Convert parsed format to expected format
                parsed_tools.iter().enumerate().map(|(idx, (name, input))| {
                    (format!("tool_{}", idx), name.clone(), input.clone())
                }).collect()
            } else {
                Vec::new()
            };

            if !tools_to_execute.is_empty() {
                info!("Executing {} tool calls", tools_to_execute.len());

                // Convert to ApiResponse format for execution
                let mut blocks = Vec::new();
                for (id, tool_name, input) in &tools_to_execute {
                    blocks.push(ContentBlock::ToolUse {
                        id: id.clone(),
                        name: tool_name.clone(),
                        input: input.clone(),
                    });
                }

                let tool_api_response = ApiResponse {
                    id: "tool_call".to_string(),
                    response_type: "message".to_string(),
                    role: "assistant".to_string(),
                    content: blocks,
                    stop_reason: None,
                    usage: None,
                };

                let tool_results = self
                    .executor
                    .execute_calls(&tool_api_response, &self.ctx)
                    .await
                    .context("Tool execution failed")?;

                // For simple local API: return text result directly
                let result_texts: Vec<String> = tool_results
                    .iter()
                    .map(|r| {
                        let content = r.output_content();
                        content
                    })
                    .collect();

                // Set final response with tool output
                final_assistant_response = Some(result_texts.join("\n"));

                // Add tool execution message to history
                current_messages.push(Message::assistant(&format!("Tool result: {}",
                    result_texts.join("; "))));

                all_tool_results.extend(tool_results);

                // For local models, break after tool execution
                break;

                // Check if any tool failed
                let has_failures = all_tool_results.iter().any(|r| !r.is_success());
                if has_failures {
                    warn!("Some tools failed, continuing");
                }

                iteration += 1;
                iteration_count += 1;
            } else {
                // No tools and we already handled text above
                break;
            }
        }

        Ok(ReplResult {
            messages: current_messages,
            tool_results: all_tool_results,
            assistant_response: final_assistant_response,
            iterations_used: iteration_count,
        })
    }

    /// Get a user-friendly summary of the last execution
    pub fn execution_summary(&self, result: &ReplResult) -> String {
        if result.tool_results.is_empty() {
            "No tools executed".to_string()
        } else {
            self.executor.execution_summary(&result.tool_results)
        }
    }
}

/// Result of processing a user message
#[derive(Debug, Clone)]
pub struct ReplResult {
    /// Complete conversation history
    pub messages: Vec<Message>,
    /// All tool executions
    pub tool_results: Vec<ToolCallResult>,
    /// Final assistant text response
    pub assistant_response: Option<String>,
    /// Number of iterations used (tool loops)
    pub iterations_used: usize,
}

impl ReplResult {
    pub fn has_errors(&self) -> bool {
        self.tool_results.iter().any(|r| !r.is_success())
    }

    pub fn get_failed_tools(&self) -> Vec<&ToolCallResult> {
        self.tool_results
            .iter()
            .filter(|r| !r.is_success())
            .collect()
    }

    pub fn get_tool_summary(&self) -> String {
        if self.tool_results.is_empty() {
            return String::new();
        }

        let summaries: Vec<String> = self
            .tool_results
            .iter()
            .map(|r| {
                let status = if r.is_success() { "✓" } else { "✗" };
                format!("{} {}({}ms)", status, r.tool_name, r.duration_ms)
            })
            .collect();

        format!("Tools: {}", summaries.join(", "))
    }
}

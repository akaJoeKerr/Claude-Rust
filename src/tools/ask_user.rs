//! AskUserQuestion tool - prompt user for input
//!
//! Learning from Claude Code AskUserQuestionTool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult, tool_metadata};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io;

pub const TOOL_NAME: &str = "ask_user_question";

/// Ask user a question during execution
#[derive(Debug)]
pub struct AskUserQuestionTool;

#[derive(Debug, Deserialize)]
struct QuestionInput {
    question: String,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    default: Option<String>,
}

#[derive(Debug, Serialize)]
struct AnswerOutput {
    answer: String,
}

#[async_trait]
impl Tool for AskUserQuestionTool {
    fn name(&self) -> &'static str {
        TOOL_NAME
    }

    fn description(&self) -> &'static str {
        "Ask the user a question and wait for their response"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "question": {
                    "type": "string",
                    "description": "The question to ask the user"
                },
                "options": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional list of valid answers"
                },
                "default": {
                    "type": "string",
                    "description": "Default answer if user provides none"
                }
            },
            "required": ["question"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let q_input: QuestionInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        // Print question to user
        println!();
        println!("❓ Question: {}", q_input.question);

        // Show options if provided
        if !q_input.options.is_empty() {
            println!("Options:");
            for (i, opt) in q_input.options.iter().enumerate() {
                println!("  {}. {}", i + 1, opt);
            }
            println!();
        } else {
            print!("Your answer: ");
            use std::io::{self, Write};
            io::stdout().flush().ok();
        }

        // Read answer from stdin
        let mut answer = String::new();
        if let Err(e) = io::stdin().read_line(&mut answer) {
            return ToolResult::Error(format!("Failed to read answer: {}", e));
        }

        let answer = answer.trim().to_string();

        // If answer is empty and default exists, use default
        let answer = if answer.is_empty() {
            q_input.default.unwrap_or_else(|| answer.clone())
        } else {
            // Check if answer is a number (selected option)
            if !q_input.options.is_empty() {
                if let Ok(idx) = answer.parse::<usize>() {
                    if idx > 0 && idx <= q_input.options.len() {
                        q_input.options[idx - 1].clone()
                    } else {
                        answer
                    }
                } else {
                    answer
                }
            } else {
                answer
            }
        };

        ToolResult::Success(json!(AnswerOutput { answer }))
    }
}

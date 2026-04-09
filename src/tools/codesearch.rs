//! CodeSearch tool - search code using Exa AI
//!
//! Learning from OpenCode codesearch.ts

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const TOOL_NAME: &str = "codesearch";

#[derive(Debug)]
pub struct CodeSearchTool;

#[derive(Debug, Deserialize)]
struct CodeSearchInput {
    pub query: String,
    #[serde(default = "default_num_results")]
    pub num_results: usize,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub type_: Option<String>,
}

fn default_num_results() -> usize { 8 }

#[async_trait]
impl Tool for CodeSearchTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Search code using Exa AI - finds relevant code snippets from the web"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Search query" },
                "num_results": { "type": "number", "description": "Number of results (default 8)" },
                "language": { "type": "string", "description": "Filter by language (e.g., python, rust)" },
                "type": { "type": "string", "enum": ["code", "repo", "docs"], "description": "Search type" }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: CodeSearchInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let client = reqwest::Client::new();
        let api_key = std::env::var("EXA_API_KEY").ok();
        
        if api_key.is_none() {
            return ToolResult::Error("EXA_API_KEY not set".to_string());
        }

        let query = format!(
            "{} {}",
            inp.query,
            inp.language.as_ref().map(|l| format!("language:{}", l)).unwrap_or_default()
        );

        let url = "https://api.exa.ai/search";
        
        let body = serde_json::json!({
            "query": query,
            "num_results": inp.num_results,
            "type": inp.type_.as_deref().unwrap_or("code")
        });

        let resp = client.post(url)
            .header("Authorization", format!("Bearer {}", api_key.unwrap()))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await;

        match resp {
            Ok(r) if r.status().is_success() => {
                match r.json::<serde_json::Value>().await {
                    Ok(data) => ToolResult::Success(data),
                    Err(e) => ToolResult::Error(format!("Parse error: {}", e)),
                }
            }
            Ok(r) => ToolResult::Error(format!("API error: {}", r.status())),
            Err(e) => ToolResult::Error(format!("Request error: {}", e)),
        }
    }
}

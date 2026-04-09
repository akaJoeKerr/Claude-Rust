//! ToolSearch tool - search for available tools

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use crate::tools::ToolRegistry;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

pub const TOOL_NAME: &str = "tool_search";

pub struct ToolSearchTool {
    registry: Arc<ToolRegistry>,
}

#[derive(Debug, Deserialize)]
struct SearchInput {
    pub query: String,
    pub limit: Option<usize>,
}

impl ToolSearchTool {
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl Tool for ToolSearchTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Search for tools by name or description"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Search term" },
                "limit": { "type": "number", "description": "Max results (default 10)" }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: SearchInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let query = inp.query.to_lowercase();
        let limit = inp.limit.unwrap_or(10);

        let all_tools = self.registry.all_tools();
        let mut matches = Vec::new();

        for tool in all_tools {
            let name = tool.name().to_lowercase();
            let description = tool.description().to_lowercase();

            if name.contains(&query) || description.contains(&query) {
                matches.push(serde_json::json!({
                    "name": tool.name(),
                    "description": tool.description(),
                    "input_schema": tool.input_schema(),
                }));

                if matches.len() >= limit {
                    break;
                }
            }
        }

        ToolResult::Success(json!({
            "query": inp.query,
            "tools": matches
        }))
    }
}

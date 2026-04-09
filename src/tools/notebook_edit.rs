//! NotebookEdit tool - edit Jupyter notebooks
//!
//! Learning from Claude Code NotebookEditTool

use crate::types::{Tool, ToolContext, ToolInput, ToolResult};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const TOOL_NAME: &str = "notebook_edit";

#[derive(Debug)]
pub struct NotebookEditTool;

#[derive(Debug, Deserialize)]
struct NotebookInput {
    pub path: String,
    pub cell_index: Option<usize>,
    pub source: Option<String>,
    pub outputs: Option<Vec<serde_json::Value>>,
}

#[async_trait]
impl Tool for NotebookEditTool {
    fn name(&self) -> &'static str { TOOL_NAME }

    fn description(&self) -> &'static str {
        "Edit Jupyter notebooks - modify cells and outputs"
    }

    fn input_schema(&self) -> crate::types::ToolInput {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path to .ipynb file" },
                "cell_index": { "type": "number", "description": "Cell to modify" },
                "source": { "type": "string", "description": "New cell content" },
                "outputs": { "type": "array", "description": "Cell outputs" }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let inp: NotebookInput = match serde_json::from_value(input) {
            Ok(i) => i,
            Err(e) => return ToolResult::Error(format!("Invalid input: {}", e)),
        };

        let path = std::path::Path::new(&inp.path);
        if !path.exists() {
            return ToolResult::Error(format!("File not found: {}", inp.path));
        }

        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => return ToolResult::Error(format!("Read error: {}", e)),
        };

        let mut notebook: serde_json::Value = match serde_json::from_str(&content) {
            Ok(n) => n,
            Err(e) => return ToolResult::Error(format!("Parse error: {}", e)),
        };

        if let Some(idx) = inp.cell_index {
            if let Some(cells) = notebook["cells"].as_array_mut() {
                if idx < cells.len() {
                    if let Some(source) = inp.source {
                        cells[idx]["source"] = serde_json::Value::String(source);
                    }
                    if let Some(outputs) = inp.outputs {
                        cells[idx]["outputs"] = serde_json::json!(outputs);
                    }
                }
            }
        }

        let output = match serde_json::to_string_pretty(&notebook) {
            Ok(o) => o,
            Err(e) => return ToolResult::Error(format!("Serialize error: {}", e)),
        };

        if let Err(e) = std::fs::write(path, &output) {
            return ToolResult::Error(format!("Write error: {}", e));
        }

        ToolResult::Success(json!({ "status": "updated", "path": inp.path }))
    }
}

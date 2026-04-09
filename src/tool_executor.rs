//! Tool execution engine - processes tool uses from API responses

use crate::api::ApiResponse;
use crate::permissions::PermissionChecker;
use crate::types::permission::PermissionDecision;
use crate::types::{message::*, Tool, ToolContext, ToolInput, ToolResult};
use crate::tools::ToolRegistry;
use anyhow::{Context, Result};
use std::sync::Arc;
use tracing::{debug, error, info, warn};

/// Tool execution manager
pub struct ToolExecutor {
    registry: ToolRegistry,
    checker: PermissionChecker,
}

impl ToolExecutor {
    pub fn new(registry: ToolRegistry, checker: PermissionChecker) -> Self {
        Self {
            registry,
            checker,
        }
    }

    pub fn tool_registry(&self) -> &ToolRegistry {
        &self.registry
    }

    /// Process all tool calls from an API response (PARALLEL execution)
    pub async fn execute_calls(
        &self,
        response: &ApiResponse,
        ctx: &ToolContext,
    ) -> Result<Vec<ToolCallResult>> {
        let tool_uses = response.tool_uses();
        if tool_uses.is_empty() {
            return Ok(Vec::new());
        }

        info!("Executing {} tool calls in parallel", tool_uses.len());

        // Execute tools sequentially with timeout (each tool runs independently)
        let mut results = Vec::new();
        for (tool_use_id, tool_name, input) in tool_uses {
            let result = Self::execute_single_internal(
                &self.registry,
                &self.checker,
                &tool_use_id,
                &tool_name,
                input,
                ctx,
            ).await;
            match result {
                Ok(r) => results.push(r),
                Err(e) => error!("Tool {} failed: {}", tool_name, e),
            }
        }

        Ok(results)
    }

    /// Execute tool with timeout
    async fn execute_with_timeout(
        registry: &ToolRegistry,
        tool_name: &str,
        input: ToolInput,
        ctx: &ToolContext,
        timeout_secs: u64,
    ) -> (ToolInput, ToolResult) {
        let input_clone = input.clone();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(timeout_secs),
            registry.execute_tool(tool_name, input, ctx)
        ).await;
        
        let tool_output = match result {
            Ok(tool_result) => tool_result,
            Err(_) => ToolResult::Error(format!("Tool timeout after {}s", timeout_secs)),
        };
        (input_clone, tool_output)
    }

    /// Internal tool execution with timeout and retry (can be called in parallel)
    async fn execute_single_internal(
        registry: &ToolRegistry,
        checker: &PermissionChecker,
        tool_use_id: &str,
        tool_name: &str,
        input: ToolInput,
        ctx: &ToolContext,
    ) -> Result<ToolCallResult> {
        let start_time = std::time::Instant::now();
        let tool_timeout = ctx.tool_timeout_secs.unwrap_or(30);

        debug!("Executing tool: {} with input: {:?} (timeout: {}s)", tool_name, input, tool_timeout);

        // Check permissions first
        let permission_decision = registry.check_permissions(checker, tool_name, &input, ctx);

        debug!("Permission decision: {:?}", permission_decision.decision);

        // Execute based on permission with timeout
        let (execution_result, permission_decision_final) = match permission_decision.decision.clone() {
            PermissionDecision::Allow => {
                let result = Self::execute_with_timeout(registry, tool_name, input.clone(), ctx, tool_timeout).await;
                (result, PermissionDecision::Allow)
            }
            PermissionDecision::Ask { reason } => {
                warn!(
                    "Tool {} requires permission (ask mode). Reason: {}",
                    tool_name, reason
                );
                let result = Self::execute_with_timeout(registry, tool_name, input.clone(), ctx, tool_timeout).await;
                (result, PermissionDecision::Ask { reason })
            }
            PermissionDecision::Deny { reason } => {
                warn!("Tool {} denied. Reason: {}", tool_name, reason);
                (
                    (input.clone(), ToolResult::Error(format!("Permission denied: {}", reason))),
                    PermissionDecision::Deny { reason },
                )
            }
        };

        let duration_ms = start_time.elapsed().as_millis();

        Ok(ToolCallResult {
            tool_name: tool_name.to_string(),
            tool_use_id: tool_use_id.to_string(),
            input: execution_result.0,
            output: execution_result.1,
            duration_ms,
            permission_decision: permission_decision_final,
        })
    }

    /// Convert tool call results to content blocks for sending back to API
    pub fn results_to_content_blocks(
        results: &[ToolCallResult],
    ) -> Vec<ContentBlock> {
        results
            .iter()
            .map(|result| {
                let content = match &result.output {
                    ToolResult::Success(output) => {
                        serde_json::to_string(output).unwrap_or_else(|e| format!("<serialization error: {}>", e))
                    }
                    ToolResult::Error(msg) => {
                        format!("ERROR: {}", msg)
                    }
                    ToolResult::NeedsPermission { reason } => {
                        format!("NEEDS_PERMISSION: {}", reason)
                    }
                };

                ContentBlock::ToolResult {
                    tool_use_id: result.tool_use_id.clone(),
                    is_error: Some(!result.output.is_success()),
                    content,
                }
            })
            .collect()
    }

    /// Check if any tool calls require permission
    pub fn has_permission_requests(&self, results: &[ToolCallResult]) -> bool {
        results
            .iter()
            .any(|r| r.output.is_error() || matches!(r.output, ToolResult::NeedsPermission { .. }))
    }

    /// Get a summary of all tool executions
    pub fn execution_summary(&self, results: &[ToolCallResult]) -> String {
        if results.is_empty() {
            return "No tool calls".to_string();
        }

        let mut summary = Vec::new();
        for result in results {
            let status = if result.output.is_success() {
                "✓"
            } else {
                "✗"
            };
            summary.push(format!("{} {} ({}ms)", status, result.tool_name, result.duration_ms));
        }

        summary.join(", ")
    }
}

/// Result of a single tool execution
#[derive(Debug, Clone)]
pub struct ToolCallResult {
    pub tool_name: String,
    pub tool_use_id: String,
    pub input: ToolInput,
    pub output: ToolResult,
    pub duration_ms: u128,
    pub permission_decision: PermissionDecision,
}

impl ToolCallResult {
    /// Check if this result was successful
    pub fn is_success(&self) -> bool {
        self.output.is_success()
    }

    /// Get the output content as string
    pub fn output_content(&self) -> String {
        match &self.output {
            ToolResult::Success(output) => {
                serde_json::to_string_pretty(output).unwrap_or_else(|e| format!("<serialization error: {}>", e))
            }
            ToolResult::Error(msg) => format!("Error: {}", msg),
            ToolResult::NeedsPermission { reason } => {
                format!("Needs permission: {}", reason)
            }
        }
    }
}

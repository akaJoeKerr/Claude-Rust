//! Workflow system - multi-step automation

use crate::tools::ToolRegistry;
use crate::types::{ToolContext, ToolResult};
use anyhow::Result;
use async_recursion::async_recursion;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workflow {
    pub name: String,
    pub description: String,
    pub steps: Vec<WorkflowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStep {
    ToolCall { tool: String, input: serde_json::Value },
    Sequential { steps: Vec<WorkflowStep> },
    Parallel { steps: Vec<WorkflowStep> },
    Conditional { condition: String, then_step: Box<WorkflowStep>, else_step: Option<Box<WorkflowStep>> },
    Loop { step: Box<WorkflowStep>, iterations: u32 },
}

pub struct WorkflowExecutor {
    tool_registry: ToolRegistry,
}

impl WorkflowExecutor {
    pub fn new(tool_registry: ToolRegistry) -> Self {
        Self { tool_registry }
    }

    pub async fn execute(&self, workflow: &Workflow, ctx: &ToolContext) -> Result<WorkflowResult> {
        let start = std::time::Instant::now();
        let mut results = Vec::new();

        for step in &workflow.steps {
            let step_result = self.run_step(step, ctx).await?;
            results.push(step_result);
        }

        let success = results.iter().all(|r| r.success());
        
        Ok(WorkflowResult {
            workflow_name: workflow.name.clone(),
            success,
            steps: results,
            duration_ms: start.elapsed().as_millis() as u64,
        })
    }

    #[async_recursion]
    async fn run_step(&self, step: &WorkflowStep, ctx: &ToolContext) -> Result<StepResult> {
        match step {
            WorkflowStep::ToolCall { tool, input } => {
                let tool_result = self.tool_registry.execute_tool(tool, input.clone(), ctx).await;
                let output = match &tool_result {
                    ToolResult::Success(v) => serde_json::to_string(v).unwrap_or_else(|_| "success".to_string()),
                    ToolResult::Error(e) => format!("error: {}", e),
                    ToolResult::NeedsPermission { .. } => "needs_permission".to_string(),
                };
                Ok(StepResult::ToolCallResult { tool: tool.clone(), success: tool_result.is_success(), output })
            }
            WorkflowStep::Sequential { steps } => {
                let mut step_results = Vec::new();
                let mut all_success = true;
                for s in steps {
                    let sr = self.run_step(s, ctx).await?;
                    let current_success = sr.success();
                    step_results.push(sr);
                    if !current_success { all_success = false; break; }
                }
                Ok(StepResult::SequentialResult { steps: step_results, success: all_success })
            }
            WorkflowStep::Parallel { steps } => {
                let mut step_results = Vec::new();
                for s in steps {
                    let sr = self.run_step(s, ctx).await?;
                    step_results.push(sr);
                }
                let success = step_results.iter().all(|r| r.success());
                Ok(StepResult::ParallelResult { steps: step_results, success })
            }
            WorkflowStep::Conditional { condition, then_step, else_step } => {
                let condition_met = condition.eq_ignore_ascii_case("true");
                let branch = if condition_met { then_step } else { else_step.as_ref().unwrap_or(then_step) };
                self.run_step(branch, ctx).await
            }
            WorkflowStep::Loop { step, iterations } => {
                let mut loop_results = Vec::new();
                for _ in 0..*iterations {
                    let result = self.run_step(step, ctx).await?;
                    loop_results.push(result);
                    if !loop_results.last().map_or(true, |r| r.success()) { break; }
                }
                let success = loop_results.iter().all(|r| r.success());
                Ok(StepResult::LoopResult { iterations: loop_results.len() as u32, results: loop_results, success })
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkflowResult {
    pub workflow_name: String,
    pub success: bool,
    pub steps: Vec<StepResult>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub enum StepResult {
    ToolCallResult { tool: String, success: bool, output: String },
    SequentialResult { steps: Vec<StepResult>, success: bool },
    ParallelResult { steps: Vec<StepResult>, success: bool },
    ConditionalResult { condition_met: bool },
    LoopResult { iterations: u32, results: Vec<StepResult>, success: bool },
}

impl StepResult {
    fn success(&self) -> bool {
        match self {
            StepResult::ToolCallResult { success, .. } => *success,
            StepResult::SequentialResult { success, .. } => *success,
            StepResult::ParallelResult { success, .. } => *success,
            StepResult::ConditionalResult { .. } => true,
            StepResult::LoopResult { success, .. } => *success,
        }
    }
}

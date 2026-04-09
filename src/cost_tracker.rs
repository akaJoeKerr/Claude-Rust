//! Cost tracking for API usage

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use chrono::{DateTime, Utc};
use std::path::PathBuf;
use anyhow::Result;

/// Model usage statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelUsage {
    pub model_name: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_tokens: u64,
    pub cache_read_tokens: u64,
    pub requests: u64,
    pub total_duration_ms: u64,
}

impl ModelUsage {
    pub fn new(model_name: String) -> Self {
        Self {
            model_name,
            input_tokens: 0,
            output_tokens: 0,
            cache_creation_tokens: 0,
            cache_read_tokens: 0,
            requests: 0,
            total_duration_ms: 0,
        }
    }

    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
}

/// Total cost tracking state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostState {
    pub total_cost_usd: f64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cache_creation_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub total_requests: u64,
    pub total_duration_ms: u64,
    pub model_usage: HashMap<String, ModelUsage>,
    pub last_updated: DateTime<Utc>,
}

impl Default for CostState {
    fn default() -> Self {
        Self {
            total_cost_usd: 0.0,
            total_input_tokens: 0,
            total_output_tokens: 0,
            total_cache_creation_tokens: 0,
            total_cache_read_tokens: 0,
            total_requests: 0,
            total_duration_ms: 0,
            model_usage: HashMap::new(),
            last_updated: Utc::now(),
        }
    }
}

impl CostState {
    pub fn add_tokens(&mut self, model: &str, input: u64, output: u64, duration_ms: u64) {
        self.total_input_tokens += input;
        self.total_output_tokens += output;
        self.total_requests += 1;
        self.total_duration_ms += duration_ms;
        self.last_updated = Utc::now();

        let usage = self.model_usage
            .entry(model.to_string())
            .or_insert_with(|| ModelUsage::new(model.to_string()));

        usage.input_tokens += input;
        usage.output_tokens += output;
        usage.requests += 1;
        usage.total_duration_ms += duration_ms;
    }

    pub fn add_cache_tokens(&mut self, creation: u64, read: u64) {
        self.total_cache_creation_tokens += creation;
        self.total_cache_read_tokens += read;
        self.last_updated = Utc::now();
    }

    pub fn get_model_usage(&self, model: &str) -> Option<&ModelUsage> {
        self.model_usage.get(model)
    }
}

/// Cost tracking manager
pub struct CostTracker {
    state: Arc<Mutex<CostState>>,
    cost_per_input_token: f64,
    cost_per_output_token: f64,
    cache_storage_path: PathBuf,
}

impl CostTracker {
    pub fn new(
        cache_dir: PathBuf,
        cost_per_input_token: f64,
        cost_per_output_token: f64,
    ) -> Result<Self> {
        // Ensure cache directory exists
        std::fs::create_dir_all(&cache_dir)?;

        Ok(Self {
            state: Arc::new(Mutex::new(CostState::default())),
            cost_per_input_token,
            cost_per_output_token,
            cache_storage_path: cache_dir.join("cost_state.json"),
        })
    }

    /// Load saved cost state from disk
    pub fn load(&self) -> Result<()> {
        if self.cache_storage_path.exists() {
            let content = std::fs::read_to_string(&self.cache_storage_path)?;
            let state: CostState = serde_json::from_str(&content)?;
            *self.state.lock().unwrap() = state;
        }
        Ok(())
    }

    /// Save current cost state to disk
    pub fn save(&self) -> Result<()> {
        let state = self.state.lock().unwrap();
        let content = serde_json::to_string_pretty(&*state)?;
        std::fs::write(&self.cache_storage_path, content)?;
        Ok(())
    }

    /// Record API usage
    pub fn record_usage(
        &self,
        model: &str,
        input_tokens: u64,
        output_tokens: u64,
        duration_ms: u64,
    ) {
        let mut state = self.state.lock().unwrap();
        state.add_tokens(model, input_tokens, output_tokens, duration_ms);

        // Calculate cost
        let cost = (input_tokens as f64 * self.cost_per_input_token) +
                   (output_tokens as f64 * self.cost_per_output_token);
        state.total_cost_usd += cost;
    }

    /// Get current total cost
    pub fn get_total_cost(&self) -> f64 {
        let state = self.state.lock().unwrap();
        state.total_cost_usd
    }

    /// Get total tokens used
    pub fn get_total_tokens(&self) -> (u64, u64) {
        let state = self.state.lock().unwrap();
        (state.total_input_tokens, state.total_output_tokens)
    }

    /// Get total requests
    pub fn get_total_requests(&self) -> u64 {
        let state = self.state.lock().unwrap();
        state.total_requests
    }

    /// Get total duration
    pub fn get_total_duration_ms(&self) -> u64 {
        let state = self.state.lock().unwrap();
        state.total_duration_ms
    }

    /// Get model-specific usage
    pub fn get_model_usage(&self, model: &str) -> Option<ModelUsage> {
        let state = self.state.lock().unwrap();
        state.get_model_usage(model).cloned()
    }

    /// Get all model usage
    pub fn get_all_model_usage(&self) -> Vec<ModelUsage> {
        let state = self.state.lock().unwrap();
        state.model_usage.values().cloned().collect()
    }

    /// Format cost for display
    pub fn format_cost(&self) -> String {
        let cost = self.get_total_cost();
        if cost < 0.01 {
            format!("{}¢", (cost * 100.0).round() as i64)
        } else {
            format!("${:.2}", cost)
        }
    }

    /// Display statistics summary
    pub fn display_summary(&self) -> String {
        let (input, output) = self.get_total_tokens();
        let requests = self.get_total_requests();
        let duration = self.get_total_duration_ms();
        let cost = self.format_cost();

        format!(
            "Cost: {} | Tokens: {} in / {} out | Requests: {} | Duration: {}s",
            cost,
            input,
            output,
            requests,
            duration / 1000
        )
    }

    /// Reset all tracking
    pub fn reset(&self) -> Result<()> {
        *self.state.lock().unwrap() = CostState::default();
        self.save()
    }
}

impl Drop for CostTracker {
    fn drop(&mut self) {
        // Attempt to save on drop, ignore errors
        let _ = self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cost_tracking() {
        let temp_dir = tempfile::tempdir().unwrap();
        let tracker = CostTracker::new(
            temp_dir.path().to_path_buf(),
            0.000003,  // $0.003 per 1K input tokens
            0.000015,  // $0.015 per 1K output tokens
        ).unwrap();

        tracker.record_usage("claude-3-5-sonnet", 1000, 500, 1000);

        assert_eq!(tracker.get_total_cost(), 0.000003 * 1.0 + 0.000015 * 0.5);
        let (input, output) = tracker.get_total_tokens();
        assert_eq!(input, 1000);
        assert_eq!(output, 500);
        assert_eq!(tracker.get_total_requests(), 1);
    }
}

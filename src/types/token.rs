//! Token counting utilities

/// Estimate text tokens using a simple approximation
/// 
/// This is a rough estimate - for accurate counting, you would use a proper
/// tokenizer like tiktoken.
pub fn estimate_tokens(text: &str) -> usize {
    // Approximate: 4 characters per token for English text
    // For code, it's roughly 3-4 characters per token
    (text.chars().count() + 3) / 4
}

/// Estimate tokens in JSON value
pub fn estimate_json_tokens(value: &serde_json::Value) -> usize {
 estimate_tokens(&serde_json::to_string(value).unwrap_or_default())
}

/// Token budget tracker
#[derive(Debug, Clone)]
pub struct TokenBudget {
    pub max_tokens: usize,
    pub used_tokens: usize,
}

impl TokenBudget {
    pub fn new(max_tokens: usize) -> Self {
        Self {
            max_tokens,
            used_tokens: 0,
        }
    }

    pub fn remaining(&self) -> usize {
        self.max_tokens.saturating_sub(self.used_tokens)
    }

    pub fn budget_percent(&self) -> f64 {
        if self.max_tokens == 0 {
            0.0
        } else {
            (self.used_tokens as f64 / self.max_tokens as f64) * 100.0
        }
    }

    pub fn can_afford(&self, tokens: usize) -> bool {
        self.used_tokens + tokens <= self.max_tokens
    }

    pub fn use_tokens(&mut self, tokens: usize) -> bool {
        if self.can_afford(tokens) {
            self.used_tokens += tokens;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_tokens() {
        let text = "Hello, world! This is a test.";
        let tokens = estimate_tokens(text);
        assert!(tokens > 0);
        assert!(tokens < text.len()); // Should be fewer than character count
    }

    #[test]
    fn test_token_budget() {
        let mut budget = TokenBudget::new(100);
        assert_eq!(budget.remaining(), 100);
        assert!(budget.can_afford(50));
        assert!(budget.use_tokens(50));
        assert_eq!(budget.remaining(), 50);
        assert!(!budget.can_afford(100)); // Can't afford more than remaining
    }
}

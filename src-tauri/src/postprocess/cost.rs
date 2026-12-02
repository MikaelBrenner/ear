use serde_json::Value;

#[derive(Debug, Clone)]
pub struct PricingCatalog {
    value: Value,
}

impl PricingCatalog {
    pub fn from_value(value: Value) -> Self {
        Self { value }
    }

    pub fn stt_cost_usd(&self, model_id: &str, duration_ms: u64) -> Option<f64> {
        if crate::models::catalog::find_catalog_entry(model_id).is_some() {
            return Some(0.0);
        }
        let per_minute = self
            .value
            .get("sttPerMinuteUsd")
            .and_then(|prices| prices.get(model_id))
            .and_then(Value::as_f64)?;
        Some(per_minute * duration_ms as f64 / 60_000.0)
    }

    pub fn llm_cost_usd(
        &self,
        provider_id: &str,
        model_id: &str,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
    ) -> Option<f64> {
        let price_key = if provider_id == "ollama" {
            "local"
        } else {
            model_id
        };
        let prices = self
            .value
            .get("llmPerMillionTokensUsd")
            .and_then(|models| models.get(price_key))?;
        let input_price = prices.get("input").and_then(Value::as_f64)?;
        let output_price = prices.get("output").and_then(Value::as_f64)?;
        let input = input_tokens.unwrap_or(0) as f64 / 1_000_000.0 * input_price;
        let output = output_tokens.unwrap_or(0) as f64 / 1_000_000.0 * output_price;
        Some(input + output)
    }

    pub fn total_cost_usd(
        &self,
        stt_model_id: &str,
        duration_ms: u64,
        llm: Option<(&str, &str, Option<u64>, Option<u64>)>,
    ) -> Option<f64> {
        let stt = self.stt_cost_usd(stt_model_id, duration_ms)?;
        let llm = match llm {
            Some((provider_id, model_id, input, output)) => {
                self.llm_cost_usd(provider_id, model_id, input, output)?
            }
            None => 0.0,
        };
        Some(stt + llm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::seeds::default_pricing;

    #[test]
    fn calculates_stt_and_llm_costs() {
        let pricing = PricingCatalog::from_value(default_pricing());
        let total = pricing
            .total_cost_usd(
                "gpt-4o-mini-transcribe",
                30_000,
                Some(("openai", "gpt-4.1-mini", Some(1_000), Some(500))),
            )
            .expect("known pricing");
        assert!((total - 0.0027).abs() < 1e-9);
    }

    #[test]
    fn local_engines_and_ollama_are_explicitly_free() {
        let pricing = PricingCatalog::from_value(default_pricing());
        assert_eq!(pricing.stt_cost_usd("local-whisper", 60_000), Some(0.0));
        assert_eq!(
            pricing.llm_cost_usd("ollama", "qwen2.5:3b", Some(1_000), Some(500)),
            Some(0.0)
        );
    }

    #[test]
    fn unknown_prices_are_not_treated_as_free() {
        let pricing = PricingCatalog::from_value(default_pricing());
        assert_eq!(pricing.stt_cost_usd("unknown-model", 60_000), None);
        assert_eq!(
            pricing.llm_cost_usd("openai", "unknown-model", Some(1), Some(1)),
            None
        );
    }
}

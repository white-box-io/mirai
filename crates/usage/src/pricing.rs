//! API prices (USD per million tokens) used to estimate cost, like T3's "API estimate".
//! Defaults match model families; `~/.mirai/prices.json` overrides them: `{ "model-substring": [input, output, cache_read, cache_write] }`.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

impl Price {
    const fn new(input: f64, output: f64, cache_read: f64, cache_write: f64) -> Self {
        Self { input, output, cache_read, cache_write }
    }

    pub fn cost(&self, input: u64, cache_read: u64, cache_write: u64, output: u64) -> f64 {
        let per_million = |tokens: u64, price: f64| tokens as f64 * price / 1_000_000.0;
        per_million(input, self.input) + per_million(output, self.output) + per_million(cache_read, self.cache_read) + per_million(cache_write, self.cache_write)
    }
}

/// Checked in order; the first substring found in the model name wins.
const DEFAULT_PRICES: [(&str, Price); 10] = [
    ("opus", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("sonnet", Price::new(3.0, 15.0, 0.3, 3.75)),
    ("haiku", Price::new(1.0, 5.0, 0.1, 1.25)),
    ("fable", Price::new(3.0, 15.0, 0.3, 3.75)),
    ("gpt-5-codex", Price::new(1.25, 10.0, 0.125, 0.0)),
    ("codex", Price::new(1.25, 10.0, 0.125, 0.0)),
    ("gpt-5", Price::new(1.25, 10.0, 0.125, 0.0)),
    ("gpt-6", Price::new(1.25, 10.0, 0.125, 0.0)),
    ("o3", Price::new(2.0, 8.0, 0.5, 0.0)),
    ("o4", Price::new(1.1, 4.4, 0.275, 0.0)),
];

fn overrides() -> Vec<(String, Price)> {
    let Ok(text) = std::fs::read_to_string(paths::mirai_dir().join("prices.json")) else { return Vec::new() };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    map.into_iter()
        .filter_map(|(name, value)| {
            let numbers: Vec<f64> = value.as_array()?.iter().filter_map(Value::as_f64).collect();
            (numbers.len() == 4).then(|| (name.to_lowercase(), Price::new(numbers[0], numbers[1], numbers[2], numbers[3])))
        })
        .collect()
}

/// None = unpriced (free models, unknown names).
pub fn price_for(model: &str) -> Option<Price> {
    let model = model.to_lowercase();
    if model.contains("free") || model.starts_with("kaggle") || model.contains("qwen") {
        return Some(Price::new(0.0, 0.0, 0.0, 0.0));
    }
    if let Some((_, price)) = overrides().into_iter().find(|(name, _)| model.contains(name.as_str())) {
        return Some(price);
    }
    DEFAULT_PRICES.iter().find(|(family, _)| model.contains(family)).map(|(_, price)| *price)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_and_free_models() {
        assert_eq!(price_for("claude-opus-5-5").unwrap().output, 25.0);
        assert_eq!(price_for("gpt-6-luna").unwrap().input, 1.25);
        assert_eq!(price_for("deepseek-v4.1-flash-free").unwrap().input, 0.0);
        assert!(price_for("some-new-model").is_none());
        let cost = price_for("claude-sonnet-5-5").unwrap().cost(1_000_000, 0, 0, 1_000_000);
        assert!((cost - 18.0).abs() < 1e-9);
    }
}

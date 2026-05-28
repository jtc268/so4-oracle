use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePrice {
    pub source: String,
    pub token: String,
    pub price: i128,
}

impl SourcePrice {
    pub fn new(source: impl Into<String>, token: impl Into<String>, price: i128) -> Self {
        Self {
            source: source.into(),
            token: token.into(),
            price,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MedianPrice {
    pub token: String,
    pub price: i128,
    pub source_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedToken {
    pub token: String,
    pub source_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MedianAggregationResult {
    pub prices: Vec<MedianPrice>,
    pub skipped_tokens: Vec<SkippedToken>,
}

pub fn aggregate_median_prices(source_prices: &[SourcePrice]) -> MedianAggregationResult {
    let mut prices_by_token: BTreeMap<&str, Vec<i128>> = BTreeMap::new();
    for source_price in source_prices {
        prices_by_token
            .entry(&source_price.token)
            .or_default()
            .push(source_price.price);
    }

    let mut prices = Vec::new();
    let mut skipped_tokens = Vec::new();

    for (token, mut token_prices) in prices_by_token {
        let source_count = token_prices.len();
        if source_count < 2 {
            log_insufficient_sources(token, source_count);
            skipped_tokens.push(SkippedToken {
                token: token.to_string(),
                source_count,
            });
            continue;
        }

        token_prices.sort_unstable();
        prices.push(MedianPrice {
            token: token.to_string(),
            price: median_sorted_prices(&token_prices),
            source_count,
        });
    }

    MedianAggregationResult {
        prices,
        skipped_tokens,
    }
}

fn median_sorted_prices(sorted_prices: &[i128]) -> i128 {
    let mid = sorted_prices.len() / 2;
    if sorted_prices.len() % 2 == 1 {
        sorted_prices[mid]
    } else {
        let lower = sorted_prices[mid - 1];
        let upper = sorted_prices[mid];
        lower + ((upper - lower) / 2)
    }
}

fn log_insufficient_sources(token: &str, source_count: usize) {
    let message =
        format!("skipping {token}: fewer than 2 price sources available ({source_count})");
    #[cfg(target_arch = "wasm32")]
    worker::console_warn!("{}", message);
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
}

#[cfg(test)]
mod tests {
    use super::{aggregate_median_prices, SourcePrice};

    #[test]
    fn computes_median_for_three_source_prices() {
        let result = aggregate_median_prices(&[
            SourcePrice::new("binance", "BTC", 101),
            SourcePrice::new("coinbase", "BTC", 99),
            SourcePrice::new("kraken", "BTC", 100),
        ]);

        assert_eq!(result.prices.len(), 1);
        assert_eq!(result.prices[0].token, "BTC");
        assert_eq!(result.prices[0].price, 100);
        assert_eq!(result.prices[0].source_count, 3);
        assert!(result.skipped_tokens.is_empty());
    }

    #[test]
    fn computes_median_for_two_source_prices() {
        let result = aggregate_median_prices(&[
            SourcePrice::new("binance", "ETH", 100),
            SourcePrice::new("coinbase", "ETH", 104),
        ]);

        assert_eq!(result.prices.len(), 1);
        assert_eq!(result.prices[0].token, "ETH");
        assert_eq!(result.prices[0].price, 102);
        assert_eq!(result.prices[0].source_count, 2);
        assert!(result.skipped_tokens.is_empty());
    }

    #[test]
    fn skips_token_when_only_one_source_price_is_available() {
        let result = aggregate_median_prices(&[SourcePrice::new("binance", "XLM", 42)]);

        assert!(result.prices.is_empty());
        assert_eq!(result.skipped_tokens.len(), 1);
        assert_eq!(result.skipped_tokens[0].token, "XLM");
        assert_eq!(result.skipped_tokens[0].source_count, 1);
    }

    #[test]
    fn aggregates_each_token_independently() {
        let result = aggregate_median_prices(&[
            SourcePrice::new("binance", "BTC", 100),
            SourcePrice::new("coinbase", "BTC", 102),
            SourcePrice::new("binance", "ETH", 20),
        ]);

        assert_eq!(result.prices.len(), 1);
        assert_eq!(result.prices[0].token, "BTC");
        assert_eq!(result.prices[0].price, 101);
        assert_eq!(result.skipped_tokens.len(), 1);
        assert_eq!(result.skipped_tokens[0].token, "ETH");
    }
}

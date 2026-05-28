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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedSourcePrice {
    pub source: String,
    pub token: String,
    pub price: i128,
    pub deviation_from_median: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlierAggregationResult {
    pub prices: Vec<MedianPrice>,
    pub skipped_tokens: Vec<SkippedToken>,
    pub rejected_sources: Vec<RejectedSourcePrice>,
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

pub fn aggregate_median_prices_with_outlier_rejection(
    source_prices: &[SourcePrice],
) -> OutlierAggregationResult {
    let mut prices_by_token: BTreeMap<&str, Vec<&SourcePrice>> = BTreeMap::new();
    for source_price in source_prices {
        prices_by_token
            .entry(&source_price.token)
            .or_default()
            .push(source_price);
    }

    let mut prices = Vec::new();
    let mut skipped_tokens = Vec::new();
    let mut rejected_sources = Vec::new();

    for (token, token_source_prices) in prices_by_token {
        if token_source_prices.len() < 2 {
            log_insufficient_sources(token, token_source_prices.len());
            skipped_tokens.push(SkippedToken {
                token: token.to_string(),
                source_count: token_source_prices.len(),
            });
            continue;
        }

        let mut raw_prices: Vec<i128> = token_source_prices
            .iter()
            .map(|source_price| source_price.price)
            .collect();
        raw_prices.sort_unstable();
        let initial_median = median_sorted_prices(&raw_prices);
        let std_dev = standard_deviation(&raw_prices);
        let rejection_threshold = std_dev * 3.0;

        let mut filtered_prices = Vec::new();
        for source_price in token_source_prices {
            let deviation = abs_diff(source_price.price, initial_median);
            if (deviation as f64) > rejection_threshold {
                log_rejected_source(token, &source_price.source, deviation, std_dev);
                rejected_sources.push(RejectedSourcePrice {
                    source: source_price.source.clone(),
                    token: source_price.token.clone(),
                    price: source_price.price,
                    deviation_from_median: deviation,
                });
            } else {
                filtered_prices.push(source_price.price);
            }
        }

        if filtered_prices.len() < 2 {
            log_insufficient_sources(token, filtered_prices.len());
            skipped_tokens.push(SkippedToken {
                token: token.to_string(),
                source_count: filtered_prices.len(),
            });
            continue;
        }

        filtered_prices.sort_unstable();
        prices.push(MedianPrice {
            token: token.to_string(),
            price: median_sorted_prices(&filtered_prices),
            source_count: filtered_prices.len(),
        });
    }

    OutlierAggregationResult {
        prices,
        skipped_tokens,
        rejected_sources,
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

fn standard_deviation(prices: &[i128]) -> f64 {
    if prices.is_empty() {
        return 0.0;
    }

    let mean = prices.iter().map(|price| *price as f64).sum::<f64>() / prices.len() as f64;
    let variance = prices
        .iter()
        .map(|price| {
            let delta = *price as f64 - mean;
            delta * delta
        })
        .sum::<f64>()
        / prices.len() as f64;
    variance.sqrt()
}

fn abs_diff(left: i128, right: i128) -> i128 {
    if left >= right {
        left - right
    } else {
        right - left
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

fn log_rejected_source(token: &str, source: &str, deviation: i128, std_dev: f64) {
    let message = format!(
        "rejecting {source} price for {token}: deviation {deviation} exceeds 3σ threshold {}",
        std_dev * 3.0
    );
    #[cfg(target_arch = "wasm32")]
    worker::console_warn!("{}", message);
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
}

#[cfg(test)]
mod tests {
    use super::{
        aggregate_median_prices, aggregate_median_prices_with_outlier_rejection, SourcePrice,
    };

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

    #[test]
    fn removes_ten_x_outlier_before_final_median() {
        let mut prices = Vec::new();
        for price in 100..=110 {
            prices.push(SourcePrice::new(format!("source-{price}"), "BTC", price));
        }
        prices.push(SourcePrice::new("bad-source", "BTC", 1000));

        let result = aggregate_median_prices_with_outlier_rejection(&prices);

        assert_eq!(result.rejected_sources.len(), 1);
        assert_eq!(result.rejected_sources[0].source, "bad-source");
        assert_eq!(result.rejected_sources[0].price, 1000);
        assert_eq!(result.prices.len(), 1);
        assert_eq!(result.prices[0].token, "BTC");
        assert_eq!(result.prices[0].price, 105);
        assert_eq!(result.prices[0].source_count, 11);
        assert!(result.skipped_tokens.is_empty());
    }

    #[test]
    fn keeps_two_source_token_when_no_price_exceeds_threshold() {
        let result = aggregate_median_prices_with_outlier_rejection(&[
            SourcePrice::new("source-a", "ETH", 100),
            SourcePrice::new("source-b", "ETH", 1000),
        ]);

        assert!(result.rejected_sources.is_empty());
        assert_eq!(result.prices.len(), 1);
        assert_eq!(result.prices[0].price, 550);
        assert!(result.skipped_tokens.is_empty());
    }
}

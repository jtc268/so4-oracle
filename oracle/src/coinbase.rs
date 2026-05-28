use serde::Deserialize;
use worker::{Fetch, Url};

use crate::binance::{parse_price_to_precision, BinancePriceError};

pub const COINBASE_EXCHANGE_RATES_URL: &str = "https://api.coinbase.com/v2/exchange-rates";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoinbasePriceError {
    NetworkError(String),
    HttpError(u16),
    JsonError(String),
    PriceParseError(String),
}

impl From<BinancePriceError> for CoinbasePriceError {
    fn from(value: BinancePriceError) -> Self {
        match value {
            BinancePriceError::NetworkError(err) => CoinbasePriceError::NetworkError(err),
            BinancePriceError::HttpError(status) => CoinbasePriceError::HttpError(status),
            BinancePriceError::JsonError(err) => CoinbasePriceError::JsonError(err),
            BinancePriceError::PriceParseError(err) => CoinbasePriceError::PriceParseError(err),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CoinbaseExchangeRatesResponse {
    pub data: CoinbaseExchangeRatesData,
}

#[derive(Debug, Deserialize)]
pub struct CoinbaseExchangeRatesData {
    pub currency: String,
    pub rates: std::collections::HashMap<String, String>,
}

pub fn parse_exchange_rate_response_body(body: &str) -> Result<(String, i128), CoinbasePriceError> {
    let parsed: CoinbaseExchangeRatesResponse =
        serde_json::from_str(body).map_err(|err| CoinbasePriceError::JsonError(err.to_string()))?;

    let usd_rate = parsed.data.rates.get("USD").ok_or_else(|| {
        CoinbasePriceError::PriceParseError("missing USD exchange rate".to_string())
    })?;
    let scaled = parse_price_to_precision(usd_rate)?;
    Ok((parsed.data.currency, scaled))
}

pub fn parse_exchange_rate_http_response(
    status_code: u16,
    body: &str,
) -> Result<(String, i128), CoinbasePriceError> {
    if status_code != 200 {
        return Err(CoinbasePriceError::HttpError(status_code));
    }
    parse_exchange_rate_response_body(body)
}

pub fn parse_exchange_rate_http_result(
    response: Result<(u16, String), String>,
) -> Result<(String, i128), CoinbasePriceError> {
    let (status_code, body) = response.map_err(CoinbasePriceError::NetworkError)?;
    parse_exchange_rate_http_response(status_code, &body)
}

pub async fn fetch_usd_price(token: &str) -> Result<(String, i128), CoinbasePriceError> {
    let mut coinbase_url = Url::parse(COINBASE_EXCHANGE_RATES_URL)
        .map_err(|err| CoinbasePriceError::NetworkError(err.to_string()))?;
    coinbase_url
        .query_pairs_mut()
        .append_pair("currency", token);

    let mut response = Fetch::Url(coinbase_url)
        .send()
        .await
        .map_err(|err| CoinbasePriceError::NetworkError(err.to_string()))?;
    let status = response.status_code();
    let body = response
        .text()
        .await
        .map_err(|err| CoinbasePriceError::NetworkError(err.to_string()))?;
    parse_exchange_rate_http_result(Ok((status, body)))
}

pub async fn fetch_usd_prices(
    tokens: &[String],
) -> Result<Vec<(String, i128)>, CoinbasePriceError> {
    let mut results = Vec::with_capacity(tokens.len());
    for token in tokens {
        results.push(fetch_usd_price(token).await?);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::{
        fetch_usd_prices, parse_exchange_rate_http_response, parse_exchange_rate_http_result,
        parse_exchange_rate_response_body, CoinbasePriceError,
    };
    use crate::binance::FLOAT_PRECISION;

    #[test]
    fn parse_exchange_rate_response_extracts_usd_rate() {
        let body = r#"{"data":{"currency":"BTC","rates":{"USD":"67321.125","EUR":"61900.1"}}}"#;
        let parsed = parse_exchange_rate_response_body(body).unwrap();
        assert_eq!(parsed.0, "BTC");
        assert_eq!(parsed.1, 67321 * FLOAT_PRECISION + (FLOAT_PRECISION / 8));
    }

    #[test]
    fn parse_exchange_rate_response_missing_usd_rate_returns_error() {
        let body = r#"{"data":{"currency":"BTC","rates":{"EUR":"61900.1"}}}"#;
        let err = parse_exchange_rate_response_body(body).unwrap_err();
        assert_eq!(
            err,
            CoinbasePriceError::PriceParseError("missing USD exchange rate".to_string())
        );
    }

    #[test]
    fn parse_exchange_rate_http_response_non_200_returns_error() {
        let err = parse_exchange_rate_http_response(503, "{}").unwrap_err();
        assert_eq!(err, CoinbasePriceError::HttpError(503));
    }

    #[test]
    fn parse_exchange_rate_http_result_network_failure_returns_error() {
        let err = parse_exchange_rate_http_result(Err("timeout".to_string())).unwrap_err();
        assert_eq!(err, CoinbasePriceError::NetworkError("timeout".to_string()));
    }

    #[test]
    fn parse_exchange_rate_http_result_handles_mocked_success_response() {
        let body = r#"{"data":{"currency":"ETH","rates":{"USD":"2499.50"}}}"#.to_string();
        let parsed = parse_exchange_rate_http_result(Ok((200, body))).unwrap();
        assert_eq!(parsed.0, "ETH");
        assert_eq!(parsed.1, 2499 * FLOAT_PRECISION + (FLOAT_PRECISION / 2));
    }

    #[test]
    fn fetch_usd_prices_public_api_is_available() {
        let _ = fetch_usd_prices;
    }
}

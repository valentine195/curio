use curio_core::SourceError;
use governor::{
    clock::DefaultClock,
    state::{InMemoryState, NotKeyed},
    Quota, RateLimiter,
};
use rand::Rng;
use reqwest::{header::HeaderMap, Client, Response, StatusCode};
use std::num::NonZeroU32;
use std::time::Duration;

pub const DEFAULT_USER_AGENT: &str = "Curio/2.0 (+https://curio.javalent.com)";

pub struct RateLimitedClient {
    client: Client,
    limiter: RateLimiter<NotKeyed, InMemoryState, DefaultClock>,
}

impl RateLimitedClient {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent(DEFAULT_USER_AGENT)
            .timeout(Duration::from_secs(60))
            .build()?;

        // Convert rps into governor Quota (supporting fractional RPS down to 0.1)
        let per_10s = ((rate_limit_rps.max(0.1)) * 10.0).round() as u32;
        let nz = NonZeroU32::new(per_10s.max(1)).unwrap();
        let burst = if rate_limit_rps < 1.0 { 1 } else { 2 };
        let quota = Quota::with_period(Duration::from_secs(10) / nz.get())
            .unwrap_or_else(|| Quota::per_second(NonZeroU32::new(1).unwrap()))
            .allow_burst(NonZeroU32::new(burst).unwrap());
        let limiter = RateLimiter::direct(quota);

        Ok(Self { client, limiter })
    }

    pub async fn get_with_headers(
        &self,
        url: &str,
        extra_headers: Option<&HeaderMap>,
    ) -> Result<Response, SourceError> {
        let max_retries = 4u32;

        for attempt in 0..=max_retries {
            self.limiter.until_ready().await;

            let mut req = self.client.get(url);
            if let Some(hdrs) = extra_headers {
                req = req.headers(hdrs.clone());
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    if attempt == max_retries {
                        return Err(SourceError::Http(e.to_string()));
                    }
                    let wait = backoff_with_jitter(attempt, None);
                    tracing::warn!(url, attempt, ?wait, error = %e, "Upstream request error; retrying");
                    tokio::time::sleep(wait).await;
                    continue;
                }
            };

            let status = resp.status();
            if status.is_success() {
                return Ok(resp);
            }

            if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE
            {
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok());

                if attempt == max_retries {
                    return Err(SourceError::RateLimited {
                        retry_after_secs: retry_after,
                        message: format!("HTTP {status} for {url}"),
                    });
                }

                // When upstream omits Retry-After on 429, back off more generously (5s, 10s, 20s, 40s)
                let fallback_secs = if status == StatusCode::TOO_MANY_REQUESTS {
                    Some(5u64 << attempt.min(4))
                } else {
                    None
                };
                let wait = backoff_with_jitter(attempt, retry_after.or(fallback_secs));
                tracing::warn!(url, %status, attempt, ?wait, "Rate limited by upstream; backing off");
                tokio::time::sleep(wait).await;
                continue;
            }

            if status.is_server_error() && attempt < max_retries {
                let wait = backoff_with_jitter(attempt, None);
                tracing::warn!(url, %status, attempt, ?wait, "Upstream 5xx; retrying");
                tokio::time::sleep(wait).await;
                continue;
            }

            return Err(SourceError::Http(format!("HTTP {status} for {url}")));
        }

        Err(SourceError::Http(format!("Exhausted retries for {url}")))
    }

    pub async fn get(&self, url: &str) -> Result<Response, SourceError> {
        self.get_with_headers(url, None).await
    }
}

fn backoff_with_jitter(attempt: u32, retry_after_secs: Option<u64>) -> Duration {
    let base_secs = retry_after_secs.unwrap_or_else(|| 1u64 << attempt.min(5));
    let jitter_ms: u64 = rand::thread_rng().gen_range(100..600);
    Duration::from_secs(base_secs) + Duration::from_millis(jitter_ms)
}

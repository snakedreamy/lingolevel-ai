//! Outbound model clients. Only static error categories may cross this boundary.
mod analysis;
mod sse;
mod tts;

pub use analysis::{
    analysis_prompt, extract_json, fallback_analysis, fallback_chat, normalize_analysis,
};
pub use tts::{Tts, TtsConfig};

use futures_util::{Stream, StreamExt};
use reqwest::{
    Client, Proxy, Response, Url,
    header::{HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{pin::Pin, time::Duration};

pub struct ProviderConfig {
    pub kind: String,
    pub api_key: String,
    pub base_url: String,
    pub proxy_url: Option<String>,
    pub timeout: Duration,
    pub max_output_tokens: usize,
}

#[derive(Clone, Serialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Clone)]
pub struct ChatInput {
    pub model: String,
    pub system: String,
    pub messages: Vec<Message>,
    pub temperature: Option<f64>,
    pub thinking_effort: Option<String>,
    pub max_attempts: usize,
}

#[derive(Clone)]
struct Endpoint {
    client: Client,
    url: Url,
}

#[derive(Debug)]
enum Failure {
    Retry(&'static str),
    Stop(&'static str),
}

impl Failure {
    fn category(&self) -> String {
        match self {
            Self::Retry(s) | Self::Stop(s) => (*s).into(),
        }
    }

    fn transport(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Retry("upstream timeout")
        } else if err.is_builder() {
            Self::Stop("invalid request")
        } else {
            Self::Retry("upstream connection error")
        }
    }

    fn status(code: u16) -> Self {
        match code {
            408 | 425 | 429 | 500 | 502 | 503 | 504 | 529 => Self::Retry("upstream unavailable"),
            401 | 403 => Self::Stop("upstream authorization failed"),
            _ => Self::Stop("upstream request rejected"),
        }
    }
}

impl Endpoint {
    fn new(
        base: &str,
        auth: &'static str,
        key: &str,
        proxy: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, String> {
        let mut url = Url::parse(base.trim()).map_err(|_| "invalid base URL")?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("invalid base URL".into());
        }
        if timeout.is_zero() || key.trim().is_empty() {
            return Err("invalid client settings".into());
        }
        let mut headers = HeaderMap::new();
        let prefix = url.path().trim_end_matches('/');
        let suffix = if auth == "x-api-key" {
            headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
            if prefix.ends_with("/v1") {
                "messages"
            } else {
                "v1/messages"
            }
        } else {
            "chat/completions"
        };
        let path = format!("{prefix}/{suffix}");
        url.set_path(&path);
        let token = if auth == "authorization" {
            format!("Bearer {key}")
        } else {
            key.to_owned()
        };
        let mut value = HeaderValue::from_str(&token).map_err(|_| "invalid credential")?;
        value.set_sensitive(true);
        headers.insert(auth, value);
        // Never inherit a global proxy or forward a credential to a redirect target.
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(15).min(timeout))
            .timeout(timeout)
            .default_headers(headers);
        if let Some(raw) = proxy.map(str::trim).filter(|s| !s.is_empty()) {
            let p = Url::parse(raw).map_err(|_| "invalid proxy")?;
            if !matches!(
                p.scheme(),
                "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
            ) || p.host().is_none()
            {
                return Err("invalid proxy".into());
            }
            builder = builder.proxy(Proxy::all(p).map_err(|_| "invalid proxy")?);
        }
        let client = builder.build().map_err(|_| "client setup failed")?;
        Ok(Self { client, url })
    }

    async fn post(&self, body: &Value) -> Result<Response, Failure> {
        let response = self
            .client
            .post(self.url.clone())
            .json(body)
            .send()
            .await
            .map_err(Failure::transport)?;
        if !response.status().is_success() {
            return Err(Failure::status(response.status().as_u16()));
        }
        Ok(response)
    }
}

async fn read_json(mut response: Response, limit: usize) -> Result<Value, Failure> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(Failure::transport)? {
        if chunk.len() > limit - bytes.len() {
            return Err(Failure::Stop("oversized response"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::Retry("invalid upstream JSON"))
}

#[derive(Clone)]
pub struct Provider {
    endpoint: Endpoint,
    anthropic: bool,
    max_tokens: usize,
}

type ChatStream = Pin<Box<dyn Stream<Item = Result<String, String>> + Send>>;

impl Provider {
    /// Build an API client using only the configured address, key and explicit proxy.
    pub fn new(cfg: ProviderConfig) -> Result<Self, String> {
        let auth = match cfg.kind.as_str() {
            "anthropic" => "x-api-key",
            "openai" => "authorization",
            _ => return Err("unsupported provider".into()),
        };
        if cfg.max_output_tokens == 0 {
            return Err("invalid token limit".into());
        }
        Ok(Self {
            endpoint: Endpoint::new(
                &cfg.base_url,
                auth,
                &cfg.api_key,
                cfg.proxy_url.as_deref(),
                cfg.timeout,
            )?,
            anthropic: cfg.kind == "anthropic",
            max_tokens: cfg.max_output_tokens,
        })
    }

    fn body(&self, mut input: ChatInput, streaming: bool) -> Value {
        // Some OpenAI-compatible relays only implement SSE, even for collected replies.
        let mut body = json!({
            "model": input.model, "max_tokens": self.max_tokens,
            "stream": streaming || !self.anthropic
        });
        if self.anthropic {
            body["system"] = json!(input.system);
            if let Some(effort) = input.thinking_effort.filter(|_| self.max_tokens > 1024) {
                body["thinking"] = json!({"type":"adaptive"});
                body["output_config"] = json!({"effort":effort});
            }
        } else {
            input.messages.insert(
                0,
                Message {
                    role: "system".into(),
                    content: input.system,
                },
            );
            if let Some(temperature) = input.temperature {
                body["temperature"] = json!(temperature);
            }
            if let Some(effort) = input.thinking_effort {
                body["reasoning_effort"] = json!(effort);
            }
        }
        body["messages"] = json!(input.messages);
        body
    }

    /// The stream owns the request, body reader and retry timer. Drop cancels all three.
    pub fn stream(&self, input: ChatInput) -> ChatStream {
        let provider = self.clone();
        let attempts = input.max_attempts.max(1);
        let body = self.body(input, true);
        Box::pin(async_stream::stream! {
            for attempt in 0..attempts {
                let mut emitted = false;
                let failure = match provider.endpoint.post(&body).await {
                    Err(err) => err,
                    Ok(response) => {
                        let mut chunks = sse::decode(response, provider.anthropic);
                        loop {
                            match chunks.next().await {
                                Some(Ok(text)) => { emitted = true; yield Ok(text); }
                                Some(Err(err)) => break err,
                                None if emitted => return,
                                None => break Failure::Retry("empty upstream reply"),
                            }
                        }
                    }
                };
                if emitted || matches!(failure, Failure::Stop(_)) || attempt + 1 == attempts {
                    yield Err(failure.category());
                    return;
                }
                tokio::time::sleep(Duration::from_secs(1 << attempt.min(3))).await;
            }
        })
    }

    /// Collect a structured reply without streaming partial data to the browser.
    pub async fn complete_json(&self, input: ChatInput) -> Result<Value, String> {
        let attempts = input.max_attempts.max(1);
        let body = self.body(input, false);
        for attempt in 0..attempts {
            let result: Result<Value, Failure> = async {
                let response = self.endpoint.post(&body).await?;
                let mut chunks = sse::decode(response, self.anthropic);
                let mut content = String::new();
                while let Some(chunk) = chunks.next().await {
                    content.push_str(&chunk?);
                }
                sse::validate(&content)?;
                extract_json(&content).map_err(|_| Failure::Retry("invalid structured reply"))
            }
            .await;
            match result {
                Ok(value) => return Ok(value),
                Err(error) if attempt + 1 == attempts || matches!(error, Failure::Stop(_)) => {
                    return Err(error.category());
                }
                Err(_) => tokio::time::sleep(Duration::from_secs(1 << attempt.min(3))).await,
            }
        }
        Err("upstream request exhausted".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, http::StatusCode, routing::post};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    fn fixture(kind: &str, base_url: &str) -> Provider {
        Provider::new(ProviderConfig {
            kind: kind.into(),
            api_key: "fixture".into(),
            base_url: base_url.into(),
            proxy_url: None,
            timeout: Duration::from_secs(5),
            max_output_tokens: 2048,
        })
        .unwrap()
    }

    fn input() -> ChatInput {
        ChatInput {
            model: "model".into(),
            system: "test".into(),
            temperature: Some(0.7),
            messages: vec![Message {
                role: "user".into(),
                content: "Hi".into(),
            }],
            thinking_effort: Some("high".into()),
            max_attempts: 2,
        }
    }

    #[tokio::test]
    async fn wire_formats_and_urls() {
        let a = fixture("openai", "https://example.invalid/v1/");
        assert_eq!(a.endpoint.url.path(), "/v1/chat/completions");
        let v = a.body(input(), false);
        assert_eq!(v["stream"], true);
        assert_eq!(v["messages"][0]["role"], "system");
        assert_eq!(v["reasoning_effort"], "high");
        let mut b = fixture("anthropic", "https://example.invalid/v1/");
        assert_eq!(b.endpoint.url.path(), "/v1/messages");
        let v = b.body(input(), false);
        assert_eq!(v["stream"], false);
        assert_eq!(v["system"], "test");
        assert_eq!(v["messages"][0]["role"], "user");
        assert_eq!(v["output_config"]["effort"], "high");
        assert!(v.get("temperature").is_none());
        b.max_tokens = 1024;
        assert!(b.body(input(), true).get("thinking").is_none());
        for proxy in [
            "http://127.0.0.1:8080",
            "https://127.0.0.1:8080",
            "socks5h://127.0.0.1:1080",
        ] {
            assert!(
                Endpoint::new(
                    "https://example.invalid",
                    "api-key",
                    "fixture",
                    Some(proxy),
                    Duration::from_secs(1)
                )
                .is_ok()
            );
        }
        assert!(
            Endpoint::new(
                "https://example.invalid",
                "api-key",
                "fixture",
                Some("ftp://invalid"),
                Duration::from_secs(1)
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn retry_only_before_output() {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        let app = Router::new().route("/chat/completions", post(move || {
            let n = seen.fetch_add(1, Ordering::SeqCst);
            async move {
                let (status, body) = match n {
                    0 => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
                    1 => (StatusCode::OK, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]"),
                    _ => (StatusCode::OK, "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\ndata: {\"error\":{\"code\":503,\"message\":\"secret\"}}"),
                };
                (status, [("content-type", "text/event-stream")], body)
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = fixture(
            "openai",
            &format!("http://{}", listener.local_addr().unwrap()),
        );
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        drop(provider.stream(input()));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        let mut recovered = provider.stream(input());
        assert_eq!(recovered.next().await.unwrap().unwrap(), "ok");
        assert!(recovered.next().await.is_none());
        assert_eq!(count.load(Ordering::SeqCst), 2);
        let mut stream = provider.stream(input());
        assert_eq!(stream.next().await.unwrap().unwrap(), "partial");
        let error = stream.next().await.unwrap().unwrap_err();
        assert!(!error.contains("secret"));
        assert!(stream.next().await.is_none());
        assert_eq!(count.load(Ordering::SeqCst), 3);
        task.abort();
    }
}

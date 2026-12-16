use crate::limiter::Network;
use crate::provider::{Provider, ProviderConfig, Tts, TtsConfig};
use reqwest::Url;
use serde::Serialize;
use std::{collections::HashMap, env, io::ErrorKind, net::SocketAddr, path::Path, time::Duration};

/// Only this explicit allowlist may be serialized for the browser.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicConfig {
    pub version: &'static str,
    pub commit: &'static str,
    pub provider: String,
    pub chat_model: String,
    pub analyze_model: String,
    pub available_models: Vec<String>,
    pub base_url: String,
    pub request_timeout_ms: u64,
    pub max_output_tokens: usize,
    pub max_context_messages: usize,
    pub fill_blank_batch_size: usize,
    pub fill_blank_attempts: usize,
}

pub struct Config {
    pub bind: SocketAddr,
    pub public: PublicConfig,
    pub ai: Provider,
    pub tts: Option<Tts>,
    pub tts_max_text_chars: usize,
    pub trusted_proxies: Vec<Network>,
}

/// Merge environment and dotenv inputs without mutating the process environment.
fn read_values() -> Result<HashMap<String, String>, String> {
    let mut values = HashMap::new();
    for name in [".env.local", ".env"] {
        let entries = match dotenvy::from_path_iter(Path::new(name)) {
            Ok(entries) => entries,
            Err(dotenvy::Error::Io(err)) if err.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(format!("Cannot read {name}")),
        };
        for entry in entries {
            let (key, value) = entry.map_err(|_| format!("Invalid syntax in {name}"))?;
            values.entry(key).or_insert(value);
        }
    }
    values.extend(
        env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?))),
    );
    Ok(values)
}

/// Resolve only `PORT` for `--healthcheck` without requiring model keys.
pub fn configured_port() -> Result<u16, String> {
    let values = read_values()?;
    match values
        .get("PORT")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        None => Ok(59100),
        Some(raw) => raw
            .parse::<u16>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| String::from("PORT must be between 1 and 65535")),
    }
}

impl Config {
    /// Validate deployment options once; never print configuration values on failure.
    pub fn load() -> Result<Self, String> {
        let values = read_values()?;
        let get = |name: &str| values.get(name).map(|s| s.trim()).filter(|s| !s.is_empty());
        let require = |name: &str| get(name).ok_or_else(|| format!("{name} is required"));
        let positive = |name: &str, fallback: usize| match get(name) {
            None => Ok(fallback),
            Some(raw) => raw
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("{name} must be a positive integer")),
        };
        let kind = require("PROVIDER")?.to_ascii_lowercase();
        let prefix = match kind.as_str() {
            "openai" => "OPENAI",
            "anthropic" => "ANTHROPIC",
            _ => return Err("PROVIDER must be openai or anthropic".into()),
        };
        let variable = |suffix: &str| format!("{prefix}_{suffix}");
        let chat_model = require(&variable("CHAT_MODEL"))?.to_owned();
        let analyze_model = require(&variable("ANALYZE_MODEL"))?.to_owned();
        let mut available_models = Vec::new();
        for model in [chat_model.as_str(), analyze_model.as_str()]
            .into_iter()
            .chain(
                get(&variable("MODELS"))
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
            )
        {
            if !available_models.iter().any(|item| item == model) {
                available_models.push(model.to_owned());
            }
        }
        let base_url = checked_url(require(&variable("BASE_URL"))?, &variable("BASE_URL"))?;
        let request_timeout_ms = positive("REQUEST_TIMEOUT_MS", 180_000)? as u64;
        let max_output_tokens = positive("MAX_OUTPUT_TOKENS", 32_768)?;
        let ai = Provider::new(ProviderConfig {
            kind: kind.clone(),
            api_key: require(&variable("API_KEY"))?.to_owned(),
            base_url: base_url.clone(),
            proxy_url: get(&variable("PROXY")).map(str::to_owned),
            timeout: Duration::from_millis(request_timeout_ms),
            max_output_tokens,
        })?;
        let tts = match get("TTS_PROVIDER")
            .unwrap_or("none")
            .to_ascii_lowercase()
            .as_str()
        {
            "none" => None,
            "mimo" => Some(Tts::new(TtsConfig {
                api_key: require("MIMO_TTS_API_KEY")?.to_owned(),
                base_url: checked_url(
                    get("MIMO_TTS_BASE_URL").unwrap_or("https://api.xiaomimimo.com/v1"),
                    "MIMO_TTS_BASE_URL",
                )?,
                model: get("MIMO_TTS_MODEL").unwrap_or("mimo-v2.5-tts").to_owned(),
                proxy_url: get("MIMO_TTS_PROXY").map(str::to_owned),
                timeout: Duration::from_millis(positive("TTS_TIMEOUT_MS", 30_000)? as u64),
                voices: [
                    get("MIMO_TTS_VOICE_ZH").unwrap_or("冰糖").to_owned(),
                    get("MIMO_TTS_VOICE_EN_US").unwrap_or("Mia").to_owned(),
                    get("MIMO_TTS_VOICE_EN_GB").unwrap_or("Mia").to_owned(),
                ],
            })?),
            _ => return Err("TTS_PROVIDER must be none or mimo".into()),
        };
        let bind = SocketAddr::new(
            get("BIND_HOST")
                .unwrap_or("127.0.0.1")
                .parse()
                .map_err(|_| "BIND_HOST must be an IP address")?,
            u16::try_from(positive("PORT", 59100)?)
                .map_err(|_| "PORT must be between 1 and 65535")?,
        );
        let trusted_proxies = get("TRUST_PROXY")
            .map(|value| {
                value
                    .split(',')
                    .map(|part| Network::parse(part.trim()))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            bind,
            ai,
            tts,
            trusted_proxies,
            tts_max_text_chars: positive("TTS_MAX_TEXT_CHARS", 5000)?,
            public: PublicConfig {
                version: env!("CARGO_PKG_VERSION"),
                commit: env!("LINGOLEVEL_BUILD_COMMIT"),
                provider: kind,
                chat_model,
                analyze_model,
                available_models,
                base_url,
                request_timeout_ms,
                max_output_tokens,
                max_context_messages: positive("MAX_CONTEXT_MESSAGES", 12)?,
                fill_blank_batch_size: positive("FILL_BLANK_BATCH_SIZE", 10)?,
                fill_blank_attempts: positive("FILL_BLANK_ATTEMPTS", 2)?,
            },
        })
    }
}

/// Branches may accept HTTP for local model hosts; credentials must use key settings.
fn checked_url(raw: &str, name: &str) -> Result<String, String> {
    let err =
        || format!("{name} must be an HTTP(S) URL without credentials, a query, or a fragment");
    let url = Url::parse(raw).map_err(|_| err())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(err());
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_self_hosted_api_prefix_without_serializing_userinfo() {
        assert_eq!(
            checked_url("http://127.0.0.1:8000/v1/", "UPSTREAM").unwrap(),
            "http://127.0.0.1:8000/v1"
        );
        let err = checked_url("https://user:private@example.org/v1", "UPSTREAM").unwrap_err();
        assert!(!err.contains("private"));
        assert!(checked_url("https://example.org/v1?key=private", "UPSTREAM").is_err());
    }
}

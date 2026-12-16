//! MiMo audio uses a separate header, message order and voice per locale.
use super::{Endpoint, read_json};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::time::Duration;

pub struct TtsConfig {
    pub api_key: String,
    pub base_url: String,
    pub model: String,
    pub proxy_url: Option<String>,
    pub timeout: Duration,
    /// Voices in zh-CN, en-US, en-GB order.
    pub voices: [String; 3],
}

#[derive(Clone)]
pub struct Tts {
    endpoint: Endpoint,
    model: String,
    voices: [String; 3],
}

impl Tts {
    /// Configure the known speech service without contacting it during startup.
    pub fn new(cfg: TtsConfig) -> Result<Self, String> {
        if cfg.model.trim().is_empty() || cfg.voices.iter().any(|s| s.trim().is_empty()) {
            return Err("invalid speech configuration".into());
        }
        Ok(Self {
            endpoint: Endpoint::new(
                &cfg.base_url,
                "api-key",
                &cfg.api_key,
                cfg.proxy_url.as_deref(),
                cfg.timeout,
            )?,
            model: cfg.model,
            voices: cfg.voices,
        })
    }

    fn body(&self, text: &str, language: &str, speed: f64) -> Result<Value, String> {
        if !speed.is_finite() || speed <= 0.0 || text.trim().is_empty() {
            return Err("invalid speech input".into());
        }
        let (index, locale) = match language {
            "zh-CN" => (0, "标准普通话"),
            "en-US" => (1, "自然美式英语"),
            "en-GB" => (2, "自然英式英语"),
            _ => return Err("unsupported speech locale".into()),
        };
        let tone = if index == 0 {
            "像耐心老师朗读中文提示：清楚、温和，不夸张表演。"
        } else {
            "像英语跟读材料：发音清晰，重音和连读自然，句尾语调符合真实交流。"
        };
        let style = format!(
            "请只朗读用户提供的文本，不添加解释、标题、提示音或额外句子。\n\
             语言风格：{locale}。{tone}\n\
             速度：约为正常语速的 {speed:.1} 倍；保持可跟读，不要为了速度吞音。\n\
             保留文本原有停顿和标点；遇到缩写、数字和专有名词时按该语言的常见读法自然处理。"
        );
        Ok(json!({
            "model": self.model,
            "messages": [
                {"role": "user", "content": style},
                {"role": "assistant", "content": text}
            ],
            "audio": {"format": "wav", "voice": self.voices[index]}
        }))
    }

    /// Return only a complete RIFF/WAVE payload, never unvalidated upstream bytes.
    pub async fn synthesize(
        &self,
        text: &str,
        language: &str,
        speed: f64,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let body = self.body(text, language, speed)?;
        let response = self.endpoint.post(&body).await.map_err(|e| e.category())?;
        let v = read_json(response, 64 * 1024 * 1024)
            .await
            .map_err(|e| e.category())?;
        let encoded = v["choices"][0]["message"]["audio"]["data"]
            .as_str()
            .ok_or("missing audio data")?;
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| "invalid audio encoding")?;
        if !is_wave(&bytes) {
            return Err("invalid WAV audio".into());
        }
        Ok((bytes, "audio/wav"))
    }
}

fn is_wave(bytes: &[u8]) -> bool {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return false;
    }
    // Each read is preceded by a length check covering the whole chunk header.
    let size = |chunk: &[u8]| u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
    if size(bytes) != bytes.len() - 8 {
        return false;
    }
    let (mut fmt, mut data) = (false, false);
    let mut rest = &bytes[12..];
    while rest.len() >= 8 {
        let n = size(rest);
        if n > rest.len() - 8 {
            return false;
        }
        let end = 8 + n + (n % 2);
        if end > rest.len() {
            return false;
        }
        fmt |= &rest[..4] == b"fmt " && n >= 16;
        data |= &rest[..4] == b"data" && n > 0;
        rest = &rest[end..];
    }
    fmt && data && rest.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_checks_headers_chunks_and_trailing_bytes() {
        let mut wave = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        wave.extend_from_slice(&[1, 0, 1, 0, 192, 93, 0, 0, 128, 187, 0, 0, 2, 0, 16, 0]);
        wave.extend_from_slice(b"data\x02\0\0\0\0\0");
        assert!(is_wave(&wave));
        assert!(!is_wave(&wave[..45]));
        wave[40] = 3;
        assert!(!is_wave(&wave));
        wave[40] = 2;
        wave.push(0);
        wave[4] += 1;
        assert!(!is_wave(&wave));
        assert!(STANDARD.decode("%%=").is_err());
    }

    #[tokio::test]
    async fn request_uses_matching_voice_and_message_order() {
        let tts = Tts::new(TtsConfig {
            base_url: "https://example.invalid/v1".into(),
            api_key: "fixture".into(),
            proxy_url: None,
            model: "test".into(),
            timeout: Duration::from_secs(1),
            voices: ["zh".into(), "us".into(), "gb".into()],
        })
        .unwrap();
        for (locale, voice) in [("zh-CN", "zh"), ("en-US", "us"), ("en-GB", "gb")] {
            let v = tts.body("Hello", locale, 1.2).unwrap();
            assert_eq!(v["messages"][0]["role"], "user");
            assert!(
                v["messages"][0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("1.2 倍")
            );
            assert_eq!(
                v["messages"][1],
                json!({"role":"assistant","content":"Hello"})
            );
            assert_eq!(v["audio"], json!({"format":"wav","voice":voice}));
        }
        assert!(tts.body("hello", "unknown", 1.0).is_err());
    }
}

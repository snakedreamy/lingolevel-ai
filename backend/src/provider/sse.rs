use super::{Failure, read_json};
use futures_util::Stream;
use reqwest::Response;
use serde_json::Value;
use std::pin::Pin;

const MAX_FRAME: usize = 1024 * 1024;
const MAX_REPLY: usize = 8 * 1024 * 1024;

/// Reject an empty or oversized answer before using its text.
pub(super) fn validate(text: &str) -> Result<(), Failure> {
    let head = text
        .trim_start()
        .chars()
        .take(256)
        .collect::<String>()
        .to_ascii_lowercase();
    if head.is_empty() {
        return Err(Failure::Retry("empty upstream reply"));
    }
    if [
        "error:",
        "error -",
        "invalid api",
        "authentication",
        "unauthorized",
        "forbidden",
        "access denied",
        "not found",
        "bad request",
        "<!doctype",
        "<html",
        "{\"error\"",
        "{\"type\":\"error\"",
        "an error occurred",
    ]
    .iter()
    .any(|s| head.starts_with(*s))
    {
        return Err(Failure::Stop("invalid upstream content"));
    }
    Ok(())
}

fn check_error(v: &Value) -> Result<(), Failure> {
    let err = &v["error"];
    if err.is_null() && v["type"] != "error" {
        return Ok(());
    }
    if let Some(code) = err["code"]
        .as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .or_else(|| err["code"].as_str()?.parse::<u16>().ok())
        .filter(|n| (400..=599).contains(n))
    {
        return Err(Failure::status(code));
    }
    let kind = err["type"].as_str().unwrap_or_default();
    let message = err["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        kind,
        "rate_limit_error" | "overloaded_error" | "api_error" | "server_error"
    ) || [
        "unavailable",
        "busy",
        "overloaded",
        "rate limit",
        "timeout",
        "high demand",
        "spikes in demand",
    ]
    .iter()
    .any(|s| message.contains(*s))
    {
        Err(Failure::Retry("upstream unavailable"))
    } else {
        Err(Failure::Stop("upstream error"))
    }
}

fn full_text(v: &Value, anthropic: bool) -> Result<String, Failure> {
    check_error(v)?;
    let text = if anthropic {
        v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<String>()
    } else {
        v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    validate(&text)?;
    Ok(text)
}

/// Preserve the final delta even when its own frame terminates the stream.
fn frame(data: &str, anthropic: bool) -> Result<(String, bool), Failure> {
    if !anthropic && data.trim() == "[DONE]" {
        return Ok((String::new(), true));
    }
    let v: Value = serde_json::from_str(data).map_err(|_| Failure::Retry("invalid stream JSON"))?;
    check_error(&v)?;
    let (text, done) = if anthropic {
        let text = if v["type"] == "content_block_delta"
            && matches!(v["delta"]["type"].as_str(), None | Some("text_delta"))
        {
            v["delta"]["text"].as_str()
        } else {
            None
        };
        (text, v["type"] == "message_stop")
    } else {
        let choice = &v["choices"][0];
        (
            choice["delta"]["content"].as_str(),
            choice["finish_reason"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
        )
    };
    Ok((text.unwrap_or_default().to_owned(), done))
}

/// Decode UTF-8 only after receiving a complete line, never at a TCP chunk boundary.
#[derive(Default)]
struct Sse {
    line: Vec<u8>,
    data: String,
}

impl Sse {
    fn push(&mut self, byte: u8, anthropic: bool) -> Result<Option<(String, bool)>, Failure> {
        if self.line.len() + self.data.len() >= MAX_FRAME {
            return Err(Failure::Stop("oversized stream frame"));
        }
        if byte != b'\n' {
            self.line.push(byte);
            return Ok(None);
        }
        let line = std::str::from_utf8(&self.line)
            .map_err(|_| Failure::Retry("invalid stream encoding"))?
            .trim_start_matches('\u{feff}')
            .trim();
        let blank = line.is_empty();
        let first_line = self.data.is_empty();
        if let Some(payload) = line.strip_prefix("data:") {
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(payload.trim_start());
        }
        self.line.clear();
        // Some OpenAI relays send separate JSON lines without an empty delimiter.
        if !self.data.is_empty() && (blank || (!anthropic && self.data.trim() == "[DONE]")) {
            let result = frame(&self.data, anthropic)?;
            self.data.clear();
            return Ok(Some(result));
        }
        if !anthropic && first_line && !self.data.is_empty() {
            match frame(&self.data, false) {
                Err(Failure::Retry("invalid stream JSON")) => {}
                result => {
                    self.data.clear();
                    return result.map(Some);
                }
            }
        }
        Ok(None)
    }
}

type Decoded = Pin<Box<dyn Stream<Item = Result<String, Failure>> + Send>>;

/// Decode supported JSON or SSE frames without interpreting model text as code.
pub(super) fn decode(mut response: Response, anthropic: bool) -> Decoded {
    Box::pin(async_stream::try_stream! {
        let sse = response.headers().get("content-type").and_then(|h| h.to_str().ok())
            .is_some_and(|s| s.to_ascii_lowercase().contains("text/event-stream"));
        if !sse {
            let payload = read_json(response, MAX_REPLY).await?;
            let text = full_text(&payload, anthropic)?;
            yield text;
            return;
        }
        let mut parser = Sse::default();
        let mut remaining = MAX_REPLY;
        loop {
            let chunk = response.chunk().await.map_err(Failure::transport)?;
            // Two synthetic newlines flush an unterminated final data line at EOF.
            let bytes: &[u8] = chunk.as_deref().unwrap_or(b"\n\n");
            if chunk.is_some() {
                remaining = remaining.checked_sub(bytes.len()).ok_or(Failure::Stop("oversized response"))?;
            }
            for &b in bytes {
                if let Some((delta, done)) = parser.push(b, anthropic)? {
                    if !delta.is_empty() { yield delta; }
                    if done { return; }
                }
            }
            if chunk.is_none() {
                Err::<(), Failure>(Failure::Retry("stream closed before completion"))?;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_survive_multibyte_splits_and_ignore_thinking() {
        let bytes = concat!(
            "event: content_block_delta\r\n",
            "data: {\"type\":\"content_block_delta\",\r\n",
            "data: \"delta\":{\"type\":\"text_delta\",\"text\":\"Hello 世界\"}}\r\n\r\n"
        );
        let mut parser = Sse::default();
        let events: Vec<_> = bytes
            .bytes()
            .filter_map(|b| parser.push(b, true).unwrap())
            .collect();
        assert_eq!(events, vec![("Hello 世界".to_string(), false)]);
        assert_eq!(
            frame(r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","text":"hidden"}}"#, true).unwrap(),
            (String::new(), false)
        );
        assert!(frame(r#"{"type":"message_stop"}"#, true).unwrap().1);
        assert_eq!(
            frame(
                r#"{"choices":[{"delta":{"content":"end"},"finish_reason":"stop"}]}"#,
                false
            )
            .unwrap(),
            ("end".into(), true)
        );
        assert!(frame("[DONE]", false).unwrap().1);
    }

    #[test]
    fn rejects_oversized_unfinished_frame() {
        let mut parser = Sse {
            line: vec![b'x'; MAX_FRAME],
            data: String::new(),
        };
        assert!(matches!(parser.push(b'x', true), Err(Failure::Stop(_))));
    }

    #[test]
    fn parses_both_json_forms_and_redacts_error_details() {
        assert_eq!(full_text(&json!({"content":[
            {"type":"text","text":"a"}, {"type":"thinking","text":"hidden"}, {"type":"text","text":"b"}
        ]}), true).unwrap(), "ab");
        assert_eq!(
            full_text(&json!({"choices":[{"message":{"content":"reply"}}]}), false).unwrap(),
            "reply"
        );
        assert!(
            full_text(
                &json!({"choices":[{"message":{"content":"<html>denied"}}]}),
                false
            )
            .is_err()
        );
        let e = frame(r#"{"error":{"code":"429","message":"secret"}}"#, false).unwrap_err();
        assert!(matches!(e, Failure::Retry(_)));
        assert!(!e.category().contains("secret"));
        assert!(matches!(Failure::status(400), Failure::Stop(_)));
    }
}

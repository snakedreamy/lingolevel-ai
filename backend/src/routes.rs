use crate::{
    config::{Config, PublicConfig},
    fill_blank,
    lessons::{self, Lessons},
    limiter::{self, AI_PER_MINUTE, Limiter, TTS_PER_MINUTE},
    prompts,
    provider::{self, ChatInput, Message, Provider, Tts},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::{get, post},
};
use futures_util::StreamExt;
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    convert::Infallible,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const LEVELS: [&str; 7] = [
    "kindergarten",
    "primary_low",
    "primary_high",
    "junior",
    "senior",
    "college",
    "ielts",
];
const THINKING: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const FILL_COUNTS: std::ops::RangeInclusive<usize> = 3..=20;

struct App {
    cfg: PublicConfig,
    ai: Provider,
    tts: Option<Tts>,
    tts_max_text_chars: usize,
    lessons: Lessons,
}

type Payload = Result<Json<Value>, JsonRejection>;
type ApiResult = Result<Response, ApiError>;

struct ApiError(StatusCode, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

fn bad(code: &'static str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, code)
}

fn unpack(body: Payload) -> Result<Value, ApiError> {
    body.map(|Json(data)| data).map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "BODY_TOO_LARGE")
        } else {
            bad("INVALID_JSON")
        }
    })
}

/// Give all model-backed study operations one quota and keep speech independent of that pool.
pub fn create(config: Config, lessons: Lessons) -> Router {
    let trusted: Arc<[_]> = config.trusted_proxies.into();
    let ai_limit = Arc::new(Limiter::new(AI_PER_MINUTE, Arc::clone(&trusted)));
    let speech_limit = Arc::new(Limiter::new(TTS_PER_MINUTE, trusted));
    let app = Arc::new(App {
        cfg: config.public,
        ai: config.ai,
        tts: config.tts,
        tts_max_text_chars: config.tts_max_text_chars,
        lessons,
    });
    let study = Router::new()
        .route("/chat", post(chat))
        .route("/ask", post(ask))
        .route("/analyze", post(analyze))
        .route("/fill-blank", post(fill_blank))
        .route("/learning-practice", post(learning_practice))
        .route("/learning-evaluate", post(learning_evaluate))
        .route_layer(middleware::from_fn_with_state(ai_limit, limiter::enforce));
    let speech =
        Router::new()
            .route("/tts", post(tts))
            .route_layer(middleware::from_fn_with_state(
                speech_limit,
                limiter::enforce,
            ));
    let api = Router::new()
        .route("/server-config", get(server_config))
        .merge(study)
        .merge(speech)
        .fallback(|| async { ApiError(StatusCode::NOT_FOUND, "NOT_FOUND") })
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .with_state(app);
    Router::new().nest("/api", api)
}

async fn server_config(State(app): State<Arc<App>>) -> Response {
    let mut response = Json(&app.cfg).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn trimmed(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn level(value: &Value) -> Result<&str, ApiError> {
    value
        .as_str()
        .filter(|level| LEVELS.contains(level))
        .ok_or_else(|| bad("INVALID_LEVEL"))
}

fn thinking(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|effort| THINKING.contains(effort))
        .map(str::to_owned)
}

fn model(cfg: &PublicConfig, value: &Value, fallback: &str) -> Result<String, ApiError> {
    let Some(model) = trimmed(value) else {
        return Ok(fallback.to_owned());
    };
    cfg.available_models
        .iter()
        .any(|allowed| allowed == model)
        .then(|| model.to_owned())
        .ok_or_else(|| bad("MODEL_NOT_ALLOWED"))
}

fn seed(value: &Value) -> u64 {
    value
        .as_f64()
        .filter(|number| {
            *number >= 0.0 && *number <= (1_u64 << 53) as f64 - 1.0 && number.fract() == 0.0
        })
        .map_or(0, |number| number as u64)
}

/// Ignore non-conversation roles and keep precisely the last valid turns the server allows.
fn messages(value: &Value, cap: usize) -> Vec<Message> {
    let mut output: Vec<_> = value
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter_map(|item| {
            let role = item["role"].as_str()?;
            let content = item["content"].as_str()?;
            if !matches!(role, "user" | "assistant") || content.trim().is_empty() {
                return None;
            }
            Some(Message {
                role: role.to_owned(),
                content: content.to_owned(),
            })
        })
        .take(cap)
        .collect();
    output.reverse();
    output
}

fn bounded(text: &str, max_units: usize) -> String {
    let mut room = max_units;
    text.chars()
        .take_while(|ch| {
            if ch.len_utf16() > room {
                return false;
            }
            room -= ch.len_utf16();
            true
        })
        .collect()
}

fn recent(value: &Value, count: usize, max_units: Option<usize>) -> Vec<String> {
    let mut output: Vec<_> = value
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter_map(Value::as_str)
        .take(count)
        .map(|value| max_units.map_or_else(|| value.to_owned(), |limit| bounded(value, limit)))
        .collect();
    output.reverse();
    output
}

fn one_message(
    model: String,
    (system, user): (String, String),
    temperature: Option<f64>,
    effort: Option<String>,
    attempts: usize,
) -> ChatInput {
    ChatInput {
        model,
        system,
        messages: vec![Message {
            role: "user".to_owned(),
            content: user,
        }],
        temperature,
        thinking_effort: effort,
        max_attempts: attempts,
    }
}

enum Conversation {
    Chat {
        scenario: String,
        last_user: String,
        seed: u64,
    },
    Ask,
}

fn event(data: Value) -> Result<Event, Infallible> {
    Ok(Event::default().data(data.to_string()))
}

fn millis_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Log secret-free operational failures so operators can diagnose upstream misconfigurations.
fn log_issue(route: &str, category: &str, started: Instant) {
    eprintln!(
        "[lingolevel] POST /api/{route} -> {category} ({}ms)",
        started.elapsed().as_millis()
    );
}

/// Keep the response stream tied to the upstream future, so dropping the body cancels the fetch.
/// Only chat uses a local answer before the first upstream delta. Do not splice into partial replies.
fn respond_stream(ai: &Provider, input: ChatInput, kind: Conversation) -> Response {
    let mut upstream = ai.stream(input);
    let started = Instant::now();
    let route_name = if matches!(kind, Conversation::Ask) {
        "ask"
    } else {
        "chat"
    };
    let stream = async_stream::stream! {
        let mut emitted = false;
        let mut failed: Option<String> = None;
        while let Some(chunk) = upstream.next().await {
            match chunk {
                Ok(delta) if !delta.is_empty() => {
                    emitted = true;
                    yield event(json!({ "type": "delta", "content": delta }));
                }
                Ok(_) => (),
                Err(category) => {
                    failed = Some(category);
                    break;
                }
            }
        }
        if !emitted {
            let reason = failed.as_deref().unwrap_or("empty upstream reply");
            log_issue(route_name, reason, started);
            match kind {
                Conversation::Chat { scenario, last_user, seed } => {
                    yield event(json!({
                        "type": "delta", "content": provider::fallback_chat(Some(&scenario), &last_user, seed)
                    }));
                    yield event(json!({ "type": "done", "isFallback": true, "timestamp": millis_now() }));
                }
                Conversation::Ask => {
                    let message = if failed.is_some() { "ASK_UPSTREAM_UNAVAILABLE" } else { "ASK_FAILED" };
                    yield event(json!({ "type": "error", "message": message }));
                }
            }
        } else if let Some(reason) = failed.as_deref() {
            log_issue(route_name, reason, started);
            let message = if matches!(kind, Conversation::Ask) { "ASK_FAILED" } else { "CHAT_FAILED" };
            yield event(json!({ "type": "error", "message": message }));
        } else if matches!(kind, Conversation::Ask) {
            yield event(json!({ "type": "done", "isFallback": false }));
        } else {
            yield event(json!({ "type": "done", "isFallback": false, "timestamp": millis_now() }));
        }
    };
    let mut response = Sse::new(stream).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
        .headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

/// Validate a conversation request against allowed models, levels, and non-empty turns.
async fn chat(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    if !data["messages"].is_array() {
        return Err(bad("messages array is required"));
    }
    let model = model(&app.cfg, &data["model"], &app.cfg.chat_model)?;
    let level = level(&data["level"])?;
    let scenario = if data["scenarioInfo"].is_null() {
        None
    } else {
        let item = &data["scenarioInfo"];
        let field = |name: &str| trimmed(&item[name]).ok_or_else(|| bad("INVALID_SCENARIO"));
        Some(json!({
            "id": field("id")?, "name": field("name")?, "englishName": field("englishName")?,
            "description": field("description")?
        }))
    };
    let messages = messages(&data["messages"], app.cfg.max_context_messages);
    if messages.is_empty() {
        return Err(bad("INVALID_MESSAGES"));
    }
    let seed = seed(&data["diversitySeed"]);
    let fallback_seed = seed.wrapping_add(messages.len() as u64);
    let last_user = messages
        .iter()
        .rev()
        .find(|message| message.role == "user")
        .map(|message| bounded(&message.content, 2000))
        .unwrap_or_default();
    let scenario_id = scenario
        .as_ref()
        .and_then(|ctx| ctx["id"].as_str())
        .unwrap_or("free_chat")
        .to_owned();
    let input = ChatInput {
        model,
        messages,
        system: prompts::chat_system(level, scenario.as_ref(), seed),
        temperature: Some(0.7),
        thinking_effort: thinking(&data["thinkingEffort"]),
        max_attempts: 3,
    };
    Ok(respond_stream(
        &app.ai,
        input,
        Conversation::Chat {
            scenario: scenario_id,
            last_user,
            seed: fallback_seed,
        },
    ))
}

/// Only the requesting page may supply context; resolve lesson facts from the server's own copy.
fn ask_context(raw: &Value, lessons: &Lessons) -> Result<Option<Value>, ApiError> {
    if !raw.is_object() {
        return Ok(None);
    }
    let mut context = Map::new();
    for name in [
        "source",
        "sourceLabel",
        "focusType",
        "focusText",
        "pageContent",
        "activityPrompt",
        "learnerAnswer",
        "feedback",
    ] {
        if let Some(value) = trimmed(&raw[name]) {
            if name == "source" && !["chat", "fill-blank", "learning"].contains(&value) {
                return Err(bad("INVALID_ASK_CONTEXT_SOURCE"));
            }
            if name == "focusType" && !["word", "sentence", "section"].contains(&value) {
                return Err(bad("INVALID_ASK_FOCUS_TYPE"));
            }
            context.insert(name.to_owned(), Value::String(value.to_owned()));
        }
    }
    if let Some(id) = trimmed(&raw["lessonId"]) {
        let lesson = lessons
            .lesson_by_id(id)
            .ok_or_else(|| bad("UNKNOWN_LEARNING_LESSON"))?;
        context.insert("lesson".to_owned(), json!({
            "title": lesson["title"], "objective": lesson["objective"], "examples": lesson["examples"],
            "explanation": lesson["explanation"], "rules": lesson["rules"], "contrasts": lesson["contrasts"],
        }));
    }
    Ok(Some(Value::Object(context)))
}

async fn ask(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    let question = trimmed(&data["question"]).ok_or_else(|| bad("question is required"))?;
    let level = level(&data["level"])?;
    let model = model(&app.cfg, &data["model"], &app.cfg.chat_model)?;
    let ctx = ask_context(&data["context"], &app.lessons)?;
    let mut history = messages(&data["history"], app.cfg.max_context_messages);
    history.push(Message {
        role: "user".to_owned(),
        content: prompts::ask_user(question, ctx.as_ref()),
    });
    let input = ChatInput {
        model,
        system: prompts::ask_system(level),
        messages: history,
        temperature: Some(0.4),
        thinking_effort: thinking(&data["thinkingEffort"]),
        max_attempts: 2,
    };
    Ok(respond_stream(&app.ai, input, Conversation::Ask))
}

async fn analyze(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    let user = trimmed(&data["userMessage"]).unwrap_or_default();
    let assistant = trimmed(&data["assistantMessage"]).unwrap_or_default();
    if user.is_empty() && assistant.is_empty() {
        return Err(bad("userMessage or assistantMessage is required"));
    }
    let level = level(&data["level"])?;
    let model = model(&app.cfg, &data["model"], &app.cfg.analyze_model)?;
    let prompts =
        provider::analysis_prompt(user, assistant, level, trimmed(&data["scenarioContext"]));
    let input = one_message(model, prompts, None, thinking(&data["thinkingEffort"]), 3);
    let started = Instant::now();
    let normalized = match app.ai.complete_json(input).await {
        Ok(value) => {
            let res = provider::normalize_analysis(&value, user, assistant);
            if res.is_none() {
                log_issue("analyze", "analysis schema mismatch", started);
            }
            res
        }
        Err(category) => {
            log_issue("analyze", &category, started);
            None
        }
    };
    let fallback = normalized.is_none();
    let mut output = normalized.unwrap_or_else(|| provider::fallback_analysis(user, assistant));
    if let Some(object) = output.as_object_mut() {
        object.insert("isFallback".to_owned(), Value::Bool(fallback));
    }
    Ok(Json(output).into_response())
}

async fn tts(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let service = app
        .tts
        .as_ref()
        .ok_or(ApiError(StatusCode::SERVICE_UNAVAILABLE, "TTS_UNAVAILABLE"))?;
    let data = unpack(body)?;
    let text = trimmed(&data["text"]).ok_or_else(|| bad("INVALID_TTS_TEXT"))?;
    // minimal-debt: one request produces one clip; if a supported lesson exceeds the configured
    // text limit, add sentence-based clipping while preserving stop and playback order.
    if text.encode_utf16().count() > app.tts_max_text_chars {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "TTS_TEXT_TOO_LONG", "maxTextChars": app.tts_max_text_chars
            })),
        )
            .into_response());
    }
    let language = data["language"]
        .as_str()
        .filter(|lang| ["zh-CN", "en-US", "en-GB"].contains(lang))
        .ok_or_else(|| bad("INVALID_TTS_LANGUAGE"))?;
    let speed = data["speed"]
        .as_f64()
        .filter(|speed| (0.5..=1.5).contains(speed))
        .ok_or_else(|| bad("INVALID_TTS_SPEED"))?;
    let started = Instant::now();
    let (audio, content_type) = service
        .synthesize(text, language, speed)
        .await
        .map_err(|cat| {
            log_issue("tts", &cat, started);
            ApiError(StatusCode::BAD_GATEWAY, "TTS_FAILED")
        })?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        audio,
    )
        .into_response())
}

/// Build a full set from bounded batches and only use fallback cards of the same focus.
async fn fill_blank(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    let Some(count) = data["count"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|count| FILL_COUNTS.contains(count))
    else {
        return Err(bad("count must be an integer between 3 and 20"));
    };
    let model = model(&app.cfg, &data["model"], &app.cfg.chat_model)?;
    let level = level(&data["level"])?;
    let focus = data["focus"]
        .as_str()
        .filter(|value| ["mixed", "vocabulary", "grammar"].contains(value))
        .unwrap_or("mixed");
    let seed = seed(&data["diversitySeed"]);
    let effort = thinking(&data["thinkingEffort"]);
    let history = recent(&data["recentSentences"], 100, None);
    let mut generated = Vec::new();
    let mut is_fallback = false;
    let batch_size = app.cfg.fill_blank_batch_size;
    for offset in (0..count).step_by(batch_size) {
        let size = (count - offset).min(batch_size);
        let mut avoid = history.clone();
        avoid.extend(generated.iter().map(fill_blank::complete_sentence));
        let mut batch = Vec::new();
        for _ in 0..app.cfg.fill_blank_attempts {
            let input = one_message(
                model.clone(),
                fill_blank::prompts(size, level, focus, &avoid, seed.wrapping_add(offset as u64)),
                Some(0.65),
                effort.clone(),
                1,
            );
            if let Ok(value) = app.ai.complete_json(input).await {
                batch.extend(fill_blank::normalize_cards(&value, focus));
                batch = fill_blank::select_unique(&batch, &[], size, &avoid);
                if batch.len() == size {
                    break;
                }
            }
        }
        is_fallback |= batch.len() < size;
        generated.extend(batch);
    }
    let fallback = fill_blank::fallback_cards(level, focus, seed);
    let cards = fill_blank::select_unique(&generated, &fallback, count, &history);
    if focus != "mixed"
        && cards
            .iter()
            .any(|card| card["focusType"].as_str() != Some(focus))
    {
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "FILL_BLANK_FOCUS_MISMATCH",
        ));
    }
    if cards.len() < count {
        return Ok((StatusCode::SERVICE_UNAVAILABLE, Json(json!({
            "error": "INSUFFICIENT_FILL_BLANK_CARDS", "requestedCount": count, "availableCount": cards.len()
        }))).into_response());
    }
    let fallback_ids: HashSet<_> = fallback
        .iter()
        .filter_map(|card| card["id"].as_str())
        .collect();
    let fallback_count = cards
        .iter()
        .filter(|card| {
            card["id"]
                .as_str()
                .is_some_and(|id| fallback_ids.contains(id))
        })
        .count();
    Ok(Json(json!({ "cards": cards, "isFallback": is_fallback || fallback_count > 0, "fallbackCount": fallback_count })).into_response())
}

/// The lesson practice and scoring endpoints use streaming vendors even though their outputs are JSON.
async fn collect(ai: &Provider, input: ChatInput) -> Result<String, String> {
    let mut stream = ai.stream(input);
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        text.push_str(&chunk?);
    }
    Ok(text)
}

/// Use new structured activities when valid; otherwise return the authored lesson set.
async fn learning_practice(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    let concept = data["conceptId"].as_str().unwrap_or_default();
    let lesson = app
        .lessons
        .lesson_by_concept(concept)
        .ok_or_else(|| bad("UNKNOWN_LEARNING_CONCEPT"))?;
    let model = model(&app.cfg, &data["model"], &app.cfg.chat_model)?;
    let effort = thinking(&data["thinkingEffort"]);
    let seed = seed(&data["diversitySeed"]);
    let recent = recent(&data["recentPrompts"], 20, Some(600));
    for _ in 0..2 {
        let input = one_message(
            model.clone(),
            lessons::practice_prompt(lesson, seed, &recent),
            Some(0.45),
            effort.clone(),
            1,
        );
        match collect(&app.ai, input).await {
            Ok(text) => {
                if let Some(activities) = provider::extract_json(&text)
                    .ok()
                    .and_then(|value| lessons::normalize_practice(&value, concept, seed, &recent))
                {
                    return Ok(Json(json!({ "activities": activities })).into_response());
                }
            }
            Err(_) => break,
        }
    }
    Ok(
        Json(json!({ "activities": lessons::static_activities(lesson), "isFallback": true }))
            .into_response(),
    )
}

/// Validate the open answer and never replace a failed evaluation with a score.
async fn learning_evaluate(State(app): State<Arc<App>>, body: Payload) -> ApiResult {
    let data = unpack(body)?;
    let concept = data["conceptId"].as_str().unwrap_or_default();
    let lesson = app
        .lessons
        .lesson_by_concept(concept)
        .ok_or_else(|| bad("UNKNOWN_LEARNING_CONCEPT"))?;
    let model = model(&app.cfg, &data["model"], &app.cfg.analyze_model)?;
    let answer = trimmed(&data["answer"])
        .map(|answer| bounded(answer, 2000))
        .ok_or_else(|| bad("INVALID_LEARNING_ANSWER"))?;
    let activity = &data["activity"];
    if activity["type"].as_str() != Some("apply") || !activity["checklist"].is_array() {
        return Err(bad("INVALID_LEARNING_ANSWER"));
    }
    let field = |name: &str, max: usize| bounded(activity[name].as_str().unwrap_or_default(), max);
    let prompt = field("prompt", 600);
    let model_answer = field("modelAnswer", 500);
    let checklist: Vec<_> = activity["checklist"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(4)
        .map(|item| bounded(item, 160))
        .collect();
    if prompt.is_empty() || model_answer.is_empty() || checklist.len() < 2 {
        return Err(bad("INVALID_LEARNING_ACTIVITY"));
    }
    let clean = json!({
        "id": "evaluation", "type": "apply", "dimension": "application", "prompt": prompt,
        "explanation": field("explanation", 800), "checklist": checklist, "modelAnswer": model_answer
    });
    let input = one_message(
        model,
        lessons::evaluation_prompt(lesson, &clean, &answer),
        Some(0.2),
        thinking(&data["thinkingEffort"]),
        2,
    );
    let output = collect(&app.ai, input)
        .await
        .ok()
        .and_then(|text| provider::extract_json(&text).ok())
        .and_then(|data| lessons::normalize_evaluation(&data))
        .ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "LEARNING_EVALUATION_FAILED",
        ))?;
    Ok(Json(output).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histories_drop_non_conversation_roles_before_applying_the_limit() {
        let input = json!([
            {"role": "user", "content": "first"},
            {"role": "system", "content": "not from the learner"},
            {"role": "assistant", "content": "second"},
            {"role": "user", "content": " "}
        ]);
        let recent = messages(&input, 1);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].content, "second");
    }

    #[test]
    fn limits_keep_codepoints_whole_and_split_no_unsafe_integers() {
        assert_eq!(bounded("a𐅁好", 2), "a");
        assert_eq!(bounded("a𐅁好", 3), "a𐅁");
        assert_eq!(seed(&json!(9007199254740991_u64)), 9007199254740991);
        assert_eq!(seed(&json!(9007199254740992_u64)), 0);
        assert_eq!(seed(&json!("3")), 0);
    }
}

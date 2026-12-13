use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use worker::*;

pub fn emit(event: &str, data: Value) {
    // Emit an object so Cloudflare indexes event/data rather than an opaque string.
    let _ = (|| -> std::result::Result<JsValue, JsValue> {
        let console = js_sys::Reflect::get(&js_sys::global(), &"console".into())?;
        let observed = Date::now().as_millis();
        let time = data
            .get("timestampMs")
            .and_then(Value::as_u64)
            .unwrap_or(observed);
        let failed = event.ends_with("failed")
            || event.ends_with("error")
            || data
                .get("status")
                .and_then(Value::as_u64)
                .is_some_and(|status| status >= 400)
            || data
                .get("outcome")
                .and_then(Value::as_str)
                .is_some_and(|v| {
                    [
                        "failed",
                        "http_error",
                        "network_error",
                        "timeout",
                        "aborted",
                        "redirect",
                        "invalid_response",
                        "rejected",
                    ]
                    .contains(&v)
                });
        let log: js_sys::Function =
            js_sys::Reflect::get(&console, &if failed { "error" } else { "log" }.into())?
                .dyn_into()?;
        // OTel log data-model fields; Cloudflare also attaches its native invocation/trace metadata.
        // Keep event/data aliases for existing saved log queries.
        let value = js_sys::JSON::parse(&json!({"event":event,"eventName":event,"body":event,
            "timeUnixNano":format!("{}000000",time),"observedTimeUnixNano":format!("{}000000",observed),
            "severityNumber":if failed {17} else {9},"severityText":if failed {"ERROR"} else {"INFO"},
            "resource":{"service.name":if event.starts_with("client.") || event.starts_with("ui.") {"food-app-browser"} else {"food-app"},"service.version":data.get("release").and_then(Value::as_str).unwrap_or(RELEASE)},
            "trace_id":data.get("traceId"),"span_id":data.get("spanId"),"attributes":data,"data":data}).to_string())?;
        log.call1(&console, &value)
    })();
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientError {
    kind: String,
    asset: String,
    page: String,
    line: u32,
}

pub async fn client_error(mut request: Request) -> Result<Response> {
    if request.method() != Method::Post {
        return Response::error("Method not allowed", 405);
    }
    if request.headers().get("Origin")?.as_deref()
        != Some(request.url()?.origin().ascii_serialization().as_str())
    {
        return Response::error("Same origin required", 403);
    }
    let body = request.text().await?;
    if body.len() > 1024 {
        return Response::error("Too large", 413);
    }
    let Ok(input) = serde_json::from_str::<ClientError>(&body) else {
        return Response::error("Invalid report", 400);
    };
    if ![
        "TypeError",
        "SyntaxError",
        "ReferenceError",
        "Error",
        "unhandled_rejection",
        "missing_quick_add",
        "food_sync_failed",
    ]
    .contains(&input.kind.as_str())
        || ![
            "nutrition.js",
            "progress.js",
            "exercise-help.js",
            "workout-timer.js",
            "unknown",
        ]
        .contains(&input.asset.as_str())
        || !["/", "/progress"].contains(&input.page.as_str())
    {
        return Response::error("Invalid report", 400);
    }
    emit(
        "client.error",
        json!({"kind":input.kind,"asset":input.asset,"page":input.page,"line":input.line}),
    );
    Ok(Response::empty()?.with_status(204))
}

pub const RELEASE: &str = match option_env!("GITHUB_SHA") {
    Some(value) => value,
    None => "local",
};

pub fn worker_error_kind(error: &Error) -> &'static str {
    // Classify internal failures without exposing request contents in arbitrary error messages.
    match error {
        Error::JsError(_) | Error::Internal(_) => "javascript",
        Error::BindingError(_) => "binding",
        Error::SerdeJsonError(_) | Error::SerdeWasmBindgenError(_) | Error::Json(_) => {
            "serialization"
        }
        Error::Io(_) => "io",
        Error::Http(_) | Error::StatusCode(_) => "http",
        Error::BadEncoding | Error::Utf8Error(_) => "encoding",
        Error::BodyUsed => "body_used",
        Error::RustError(_) => "application",
        _ => "worker",
    }
}

pub fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && value.bytes().any(|b| b != b'0')
}

fn random_id() -> String {
    // Correlation identifiers only; never used for authentication or authorization.
    format!(
        "{:016x}{:016x}",
        (js_sys::Math::random() * 4503599627370496.0) as u64,
        (js_sys::Math::random() * 4503599627370496.0) as u64
    )
}

#[derive(Clone)]
pub struct Correlation {
    pub trace_id: String,
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub request_id: String,
    pub session_id: Option<String>,
    pub interaction_id: Option<String>,
}

impl Correlation {
    pub fn from_headers(headers: &axum::http::HeaderMap) -> Self {
        let header = |name: &str, len| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .filter(|v| valid_hex(v, len))
                .map(str::to_string)
        };
        let trace = headers
            .get("traceparent")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_traceparent);
        Self {
            trace_id: trace
                .map(|(trace, _)| trace.to_string())
                .unwrap_or_else(random_id),
            span_id: random_id()[16..].to_string(),
            parent_span_id: trace.map(|(_, span)| span.to_string()),
            request_id: header("x-app-request-id", 32).unwrap_or_else(random_id),
            session_id: header("x-app-session-id", 32),
            interaction_id: header("x-app-interaction-id", 16),
        }
    }
    pub fn data(&self) -> Value {
        json!({"traceId":self.trace_id,"spanId":self.span_id,"parentSpanId":self.parent_span_id,"requestId":self.request_id,"sessionId":self.session_id,"interactionId":self.interaction_id})
    }
}

fn parse_traceparent(value: &str) -> Option<(&str, &str)> {
    let parts: Vec<_> = value.split('-').collect();
    (parts.len() == 4
        && parts[0] == "00"
        && valid_hex(parts[1], 32)
        && valid_hex(parts[2], 16)
        && ["00", "01"].contains(&parts[3]))
    .then(|| (parts[1], parts[2]))
}

pub fn route(path: &str) -> &'static str {
    match path {
        "/" => "/",
        "/progress" => "/progress",
        "/api/weights" => "/api/weights",
        "/api/progress" => "/api/progress",
        "/api/photos" => "/api/photos",
        "/api/food" => "/api/food",
        "/api/food/describe" => "/api/food/describe",
        "/api/workouts/today" => "/api/workouts/today",
        "/api/workouts/sets" => "/api/workouts/sets",
        "/api/workouts/readiness" => "/api/workouts/readiness",
        "/api/db/health" => "/api/db/health",
        "/api/open-food-facts/search" => "/api/open-food-facts/search",
        _ if path.starts_with("/api/weights/") => "/api/weights/:id",
        _ if path.starts_with("/api/photos/") => "/api/photos/:id",
        _ if path.starts_with("/api/food/") => "/api/food/:id",
        _ if path.starts_with("/api/open-food-facts/products/") => {
            "/api/open-food-facts/products/:id"
        }
        _ if path.starts_with("/api/") => "/api/other",
        _ if path.starts_with("/assets/") => "/assets/:asset",
        _ => "/other",
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientBatch {
    events: Vec<ClientEvent>,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClientEvent {
    event: String,
    timestamp_ms: u64,
    sequence: u64,
    session_id: String,
    page: String,
    release: String,
    browser: String,
    os: String,
    online: bool,
    visibility: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    span_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interaction_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transport: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dropped: Option<u32>,
}

fn one_of(value: &Option<String>, allowed: &[&str]) -> bool {
    value.as_deref().is_none_or(|v| allowed.contains(&v))
}
impl ClientEvent {
    fn valid(&self) -> bool {
        [
            "ui.click",
            "ui.change",
            "ui.submit",
            "ui.input",
            "ui.focusin",
            "ui.focusout",
            "ui.invalid",
            "ui.cancel",
            "ui.close",
            "ui.toggle",
            "client.page",
            "client.visibility",
            "client.connectivity",
            "client.error",
            "client.request.started",
            "client.request.completed",
            "client.operation",
        ]
        .contains(&self.event.as_str())
            && self.timestamp_ms > 0
            && self.timestamp_ms < 4102444800000
            && self.sequence > 0
            && valid_hex(&self.session_id, 32)
            && self.trace_id.as_deref().is_none_or(|v| valid_hex(v, 32))
            && self
                .span_id
                .as_deref()
                .is_none_or(|v| self.trace_id.is_some() && valid_hex(v, 16))
            && self.request_id.as_deref().is_none_or(|v| valid_hex(v, 32))
            && self
                .interaction_id
                .as_deref()
                .is_none_or(|v| valid_hex(v, 16))
            && ["/", "/progress"].contains(&self.page.as_str())
            && (self.release == "local" || valid_hex(&self.release, 40))
            && ["edge", "firefox", "chrome", "safari", "other"].contains(&self.browser.as_str())
            && ["android", "ios", "macos", "windows", "other"].contains(&self.os.as_str())
            && ["hidden", "visible"].contains(&self.visibility.as_str())
            && self.target.as_deref().is_none_or(|v| {
                !v.is_empty()
                    && v.len() <= 160
                    && v.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.:/".contains(&b)
                    })
            })
            && self
                .route
                .as_deref()
                .is_none_or(|v| route(v) == v && v.starts_with("/api/"))
            && one_of(
                &self.method,
                &[
                    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "OTHER",
                ],
            )
            && one_of(&self.transport, &["fetch", "htmx"])
            && self
                .status
                .is_none_or(|v| v == 0 || (100..=599).contains(&v))
            && self.duration_ms.is_none_or(|v| v <= 86400000)
            && one_of(
                &self.outcome,
                &[
                    "started",
                    "success",
                    "http_error",
                    "network_error",
                    "timeout",
                    "aborted",
                    "redirect",
                    "invalid_response",
                    "failed",
                ],
            )
            && one_of(
                &self.error_kind,
                &[
                    "none",
                    "TypeError",
                    "SyntaxError",
                    "ReferenceError",
                    "Error",
                    "TimeoutError",
                    "AbortError",
                    "RangeError",
                    "unhandled_rejection",
                    "missing_quick_add",
                    "food_sync_failed",
                ],
            )
            && one_of(&self.content_type, &["json", "html", "other"])
            && one_of(
                &self.code,
                &[
                    "internal_error",
                ],
            )
            && one_of(
                &self.asset,
                &[
                    "nutrition.js",
                    "progress.js",
                    "exercise-help.js",
                    "workout-timer.js",
                    "workout-ui.js",
                    "telemetry.js",
                    "index.html",
                    "unknown",
                ],
            )
            && self.line.is_none_or(|v| v <= 1000000)
            && self.dropped.is_none_or(|v| v <= 1000000)
    }
}

pub async fn client_events(mut request: Request) -> Result<Response> {
    if request.method() != Method::Post {
        return Response::error("Method not allowed", 405);
    }
    if request.headers().get("Origin")?.as_deref()
        != Some(request.url()?.origin().ascii_serialization().as_str())
    {
        return Response::error("Same origin required", 403);
    }
    if !request
        .headers()
        .get("Content-Type")?
        .is_some_and(|v| v.starts_with("application/json"))
    {
        return Response::error("JSON required", 415);
    }
    if request
        .headers()
        .get("Content-Length")?
        .and_then(|v| v.parse::<usize>().ok())
        .is_some_and(|n| n > 24000)
    {
        return Response::error("Too large", 413);
    }
    let body = request.text().await?;
    if body.len() > 24000 {
        return Response::error("Too large", 413);
    }
    let Ok(batch) = serde_json::from_str::<ClientBatch>(&body) else {
        return Response::error("Invalid telemetry", 400);
    };
    if batch.events.is_empty()
        || batch.events.len() > 20
        || !batch.events.iter().all(ClientEvent::valid)
    {
        return Response::error("Invalid telemetry", 400);
    }
    for event in batch.events {
        let name = event.event.clone();
        emit(&name, serde_json::to_value(event)?);
    }
    Ok(Response::empty()?.with_status(204))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_trace_context_and_redacts_routes() {
        assert!(
            parse_traceparent("00-12345678901234567890123456789012-1234567890123456-01").is_some()
        );
        assert!(
            parse_traceparent("00-00000000000000000000000000000000-1234567890123456-01").is_none()
        );
        assert!(parse_traceparent("bad").is_none());
        assert_eq!(route("/api/photos/private-photo-id"), "/api/photos/:id");
        assert_eq!(route("/api/food/describe"), "/api/food/describe");
    }
}

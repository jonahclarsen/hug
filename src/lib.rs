mod food;
mod food_ai;
mod open_food_facts;
mod photos;
mod progress;
mod schema;
mod telemetry;
mod weights;
mod workouts;

use axum::{
    Router,
    body::Body,
    http::{HeaderValue, Response as HttpResponse, StatusCode, header},
    routing::get,
};
use open_food_facts::{GetProductInput, OpenFoodFactsClient, SearchProductsInput};
use serde::{Deserialize, Serialize};
use tower_service::Service;
use url::form_urlencoded;
use worker::*;

const INDEX_HTML: &str = include_str!("index.html");
const APP_CSS: &str = include_str!("../static/app.css");
const HTMX_JS: &str = include_str!("../static/htmx.min.js");

fn router() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/progress", get(progress_page))
        .route(
            "/assets/app-day.js",
            get(|| async {
                static_asset("text/javascript; charset=utf-8", include_str!("app-day.js"))
            }),
        )
        .route(
            "/assets/telemetry.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("telemetry.js"),
                )
            }),
        )
        .route(
            "/assets/progress.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("progress.js"),
                )
            }),
        )
        .route(
            "/assets/charts.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/chart.iife.js"),
                )
            }),
        )
        .route(
            "/assets/progress-data.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("progress-data.js"),
                )
            }),
        )
        .route("/healthz", get(healthz))
        .route("/hello", get(hello))
        .route("/assets/app.css", get(app_css))
        .route(
            "/assets/workout-plan.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("workout-plan.js"),
                )
            }),
        )
        .route("/assets/htmx.min.js", get(htmx_js))
        .route(
            "/assets/workout-ui.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("workout-ui.js"),
                )
            }),
        )
        .route(
            "/assets/workout-timer.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("workout-timer.js"),
                )
            }),
        )
        .route(
            "/assets/exercise-help.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("exercise-help.js"),
                )
            }),
        )
        .route(
            "/assets/nutrition.js",
            get(|| async {
                static_asset(
                    "text/javascript; charset=utf-8",
                    include_str!("nutrition.js"),
                )
            }),
        )
        .fallback(not_found)
}

#[event(fetch)]
async fn fetch(mut req: HttpRequest, env: Env, _ctx: Context) -> Result<HttpResponse<Body>> {
    if req.uri().path() == "/api/telemetry" {
        return Ok(telemetry::client_events(req.try_into()?).await?.into());
    }
    if req.uri().path() == "/api/client-errors" {
        return Ok(telemetry::client_error(req.try_into()?).await?.into());
    }
    let started = Date::now().as_millis();
    let route = telemetry::route(req.uri().path());
    let method = req.method().to_string();
    let correlation = telemetry::Correlation::from_headers(req.headers());
    req.headers_mut().insert(
        "x-app-request-id",
        HeaderValue::from_str(&correlation.request_id).unwrap(),
    );
    req.headers_mut().insert(
        "traceparent",
        HeaderValue::from_str(&format!(
            "00-{}-{}-01",
            correlation.trace_id, correlation.span_id
        ))
        .unwrap(),
    );
    let mut result = match dispatch(req, env).await {
        Ok(response) => response,
        Err(error) => {
            let mut data = correlation.data();
            data["route"] = route.into();
            data["errorKind"] = telemetry::worker_error_kind(&error).into();
            telemetry::emit("http.failed", data);
            let mut response = response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "text/plain; charset=utf-8",
                "Request failed. Please retry.",
            );
            response.headers_mut().insert(
                "x-app-error-code",
                HeaderValue::from_static("internal_error"),
            );
            response
        }
    };
    result.headers_mut().insert(
        "x-app-request-id",
        HeaderValue::from_str(&correlation.request_id).unwrap(),
    );
    result.headers_mut().insert(
        "x-app-trace-id",
        HeaderValue::from_str(&correlation.trace_id).unwrap(),
    );
    result.headers_mut().insert(
        "x-app-version",
        HeaderValue::from_static(telemetry::RELEASE),
    );
    if route != "/assets/:asset" {
        let mut data = correlation.data();
        let fields = data.as_object_mut().unwrap();
        fields.insert("route".into(), route.into());
        fields.insert("method".into(), method.clone().into());
        fields.insert("http.route".into(), route.into());
        fields.insert("http.request.method".into(), method.into());
        fields.insert(
            "http.response.status_code".into(),
            result.status().as_u16().into(),
        );
        fields.insert("status".into(), result.status().as_u16().into());
        fields.insert(
            "durationMs".into(),
            serde_json::json!(Date::now().as_millis() - started),
        );
        if let Some(code) = result
            .headers()
            .get("x-app-error-code")
            .and_then(|v| v.to_str().ok())
        {
            fields.insert("code".into(), code.into());
        }
        telemetry::emit("http.completed", data);
    }
    Ok(result)
}

async fn dispatch(req: HttpRequest, env: Env) -> Result<HttpResponse<Body>> {
    let path = req.uri().path().to_string();
    if path == "/api/progress"
        || path == "/api/db/health"
        || path == "/api/food"
        || path.starts_with("/api/food/")
        || path == "/api/photos"
        || path.starts_with("/api/photos/")
        || path == "/api/weights"
        || path.starts_with("/api/weights/")
        || path.starts_with("/api/workouts/")
    {
        return forward_to_user_data(req, &env).await;
    }
    if path.starts_with("/api/open-food-facts/") {
        return open_food_facts_request(req).await;
    }
    Ok(router().call(req).await?)
}

async fn forward_to_user_data(req: HttpRequest, env: &Env) -> Result<HttpResponse<Body>> {
    let namespace = env.durable_object("USER_DATA")?;
    let id = namespace.id_from_name("primary")?;
    let response = id.get_stub()?.fetch_with_request(req.try_into()?).await?;
    Ok(response.into())
}

async fn open_food_facts_request(req: HttpRequest) -> Result<HttpResponse<Body>> {
    let client = OpenFoodFactsClient::production()?;
    let path = req.uri().path();

    if path == "/api/open-food-facts/search" {
        let category = form_urlencoded::parse(req.uri().query().unwrap_or_default().as_bytes())
            .find_map(|(name, value)| (name == "category").then(|| value.into_owned()))
            .unwrap_or_default();
        let input = SearchProductsInput {
            category,
            page: 1,
            page_size: 5,
        };
        return match client.search_products(&input).await {
            Ok(output) => json_response(StatusCode::OK, &output),
            Err(error) => api_error(StatusCode::BAD_GATEWAY, error.to_string()),
        };
    }

    if let Some(code) = path.strip_prefix("/api/open-food-facts/products/") {
        let input = GetProductInput {
            code: code.to_string(),
        };
        return match client.get_product(&input).await {
            Ok(output) => json_response(StatusCode::OK, &output),
            Err(error) => api_error(StatusCode::BAD_GATEWAY, error.to_string()),
        };
    }

    api_error(StatusCode::NOT_FOUND, "API route not found".into())
}

async fn index() -> HttpResponse<Body> {
    response(
        StatusCode::OK,
        "text/html; charset=utf-8",
        INDEX_HTML.replace("{{APP_VERSION}}", telemetry::RELEASE),
    )
}

async fn healthz() -> HttpResponse<Body> {
    response(StatusCode::OK, "text/plain; charset=utf-8", "ok")
}

async fn hello() -> HttpResponse<Body> {
    response(
        StatusCode::OK,
        "text/html; charset=utf-8",
        r#"<p class="font-medium text-emerald-700 dark:text-emerald-300">Hello from the Rust Worker ✓</p>"#,
    )
}

async fn app_css() -> HttpResponse<Body> {
    static_asset("text/css; charset=utf-8", APP_CSS)
}

async fn htmx_js() -> HttpResponse<Body> {
    static_asset("text/javascript; charset=utf-8", HTMX_JS)
}

async fn not_found() -> HttpResponse<Body> {
    response(
        StatusCode::NOT_FOUND,
        "text/plain; charset=utf-8",
        "Not found",
    )
}

async fn progress_page() -> HttpResponse<Body> {
    response(
        StatusCode::OK,
        "text/html; charset=utf-8",
        include_str!("progress.html").replace("{{APP_VERSION}}", telemetry::RELEASE),
    )
}

fn response(
    status: StatusCode,
    content_type: &'static str,
    body: impl Into<Body>,
) -> HttpResponse<Body> {
    let mut response = HttpResponse::new(body.into());
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    // Permit the pinned chart bundle’s two style blocks and generated positioning attributes.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; style-src 'self' https://cdn.jsdelivr.net 'sha256-TBymqJXQvXKxe+z+3ydUYBErlkFFu110c5FjiVB8p+M=' 'sha256-aSysLrDECVdJ6L+jLf8CC5QKLmwRuk/OZiZk9mYky8A='; style-src-attr 'unsafe-inline'; img-src 'self' data: blob: https://raw.githubusercontent.com/yuhonas/free-exercise-db/a859101d633a01c4a1a920d6a8ce41dabba0705f/exercises/; media-src 'self' blob:; connect-src 'self'; font-src 'self' data:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    );
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(self), microphone=()"),
    );
    response
}

fn static_asset(content_type: &'static str, body: &'static str) -> HttpResponse<Body> {
    let mut response = response(StatusCode::OK, content_type, body);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Result<HttpResponse<Body>> {
    Ok(response(
        status,
        "application/json; charset=utf-8",
        serde_json::to_string(value)?,
    ))
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

fn api_error(status: StatusCode, message: String) -> Result<HttpResponse<Body>> {
    json_response(status, &ApiError { error: message })
}

#[derive(Deserialize, Serialize)]
struct DatabaseHealth {
    schema_version: u32,
    table_count: u32,
}

#[durable_object]
pub struct UserData {
    state: State,
    env: Env,
}

impl DurableObject for UserData {
    fn new(state: State, env: Env) -> Self {
        schema::migrate(&state).expect("UserData schema migration failed");
        Self { state, env }
    }

    async fn fetch(&self, req: Request) -> Result<worker::Response> {
        if req.path() == "/api/progress" {
            return progress::handle(&self.state, req);
        }
        if req.path() == "/api/food/describe" {
            return food_ai::handle(&self.state, req).await;
        }
        if req.path() == "/api/food" || req.path().starts_with("/api/food/") {
            return food::handle(&self.state, req).await;
        }
        if req.path() == "/api/photos" || req.path().starts_with("/api/photos/") {
            return photos::handle(&self.state, req).await;
        }
        if req.path() == "/api/weights" || req.path().starts_with("/api/weights/") {
            return weights::handle(&self.state, req);
        }
        if req.path().starts_with("/api/workouts/") {
            return workouts::handle(&self.state, req);
        }
        if req.path() != "/api/db/health" {
            return worker::Response::error("Not found", 404);
        }

        let health = self
            .state
            .storage()
            .sql()
            .exec(
                r#"SELECT
                    (SELECT COALESCE(MAX(version), 0) FROM _schema_migrations) AS schema_version,
                    (SELECT COUNT(*) FROM sqlite_master
                        WHERE type = 'table'
                          AND name NOT LIKE '\_cf\_%' ESCAPE '\'
                          AND name NOT LIKE 'sqlite\_%' ESCAPE '\') AS table_count"#,
                None,
            )?
            .one::<DatabaseHealth>()?;
        worker::Response::from_json(&health)
    }

    async fn alarm(&self) -> Result<worker::Response> {
        food_ai::alarm(&self.state, &self.env).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_includes_the_frontend_foundation() {
        assert!(INDEX_HTML.contains("Today's nutrition"));
        assert!(INDEX_HTML.contains("quick-food-template"));
        assert!(INDEX_HTML.contains("Workout session"));
        assert!(
            INDEX_HTML.find("id=\"food-log-date\"").unwrap()
                < INDEX_HTML.find("id=\"today\"").unwrap()
        );
        assert!(include_str!("workout-plan.js").contains("Goblet squat"));
        assert!(INDEX_HTML.contains("Saturday rest"));
        assert!(INDEX_HTML.contains("Save weight"));
        assert!(!INDEX_HTML.contains("Macros ready"));
        assert!(!INDEX_HTML.contains("Private Worker"));
        assert!(INDEX_HTML.contains("Open camera"));
        assert!(!INDEX_HTML.contains("Open Food Facts basis"));
        assert!(INDEX_HTML.contains("/assets/app.css"));
        assert!(!INDEX_HTML.contains("z-not-ready"));
    }

    #[test]
    fn generated_assets_are_present() {
        assert!(APP_CSS.contains("min-height:100dvh"));
        assert!(HTMX_JS.contains("htmx"));
    }
}

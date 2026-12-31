//! Which address leads where, and what happens to every request on the way.

use crate::feeds::{
    atom_handler, random_handler, raw_markdown_handler, rss_handler, sitemap_handler,
};
use crate::redirect::{redirect_trailing_slash, redirect_www};
use crate::security::{RateLimits, limit_requests, security_headers};
use app::{component, shell, types::AppState};
use axum::{
    Json, Router,
    extract::{Request, State},
    handler::Handler as _,
    http::{HeaderValue, StatusCode, header},
    middleware::{Next, from_fn, from_fn_with_state, map_response},
    response::{IntoResponse as _, Redirect, Response},
    routing::{any, get, get_service},
};
use leptos::prelude::provide_context;
use leptos_axum::{LeptosRoutes as _, file_and_error_handler, generate_route_list};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType};
use tower_http::compression::{CompressionLayer, Predicate as _};
use tower_http::services::ServeDir;
use tower_http::trace::{DefaultMakeSpan, TraceLayer};
use tracing::Level;

/// Whether the database has answered since the server started.
pub type Ready = Arc<AtomicBool>;

/// Server functions that used to live at the site root, and where they moved.
/// Pages on the same paths keep answering GET.
const MOVED_ENDPOINTS: [(&str, &str); 5] = [
    ("/posts", "/api/posts"),
    ("/tags", "/api/tags"),
    ("/post", "/api/post"),
    ("/contact", "/api/contact"),
    ("/references", "/api/references"),
];

fn moved_endpoints() -> Router<AppState> {
    MOVED_ENDPOINTS
        .into_iter()
        .fold(Router::new(), |router, (from, to)| {
            router.route(from, any(move || async move { Redirect::temporary(to) }))
        })
}

/// The whole site. Until `ready` is set, everything but `/health` answers that
/// it is starting up.
pub fn router(state: AppState, ready: Ready, is_production: bool) -> Router {
    let options = state.leptos_options.clone();
    let root = options.site_root.to_string();
    let packages = format!("{root}/{}", options.site_pkg_dir);
    let context = {
        let state = state.clone();
        move || provide_context(state.clone())
    };
    let fonts =
        get_service(ServeDir::new(format!("{root}/fonts"))).layer(map_response(cache_for_a_month));

    Router::new()
        .leptos_routes_with_context(&state, generate_route_list(component), context, move || {
            shell(options.clone())
        })
        .merge(moved_endpoints())
        // The old name of /notes.
        .route("/activity", any(|| async { Redirect::permanent("/notes") }))
        .route("/ready", get(|| async { "ready" }))
        .route("/rss", get(rss_handler))
        .route("/rss.xml", get(rss_handler))
        .route("/feed/rss.xml", get(rss_handler))
        .route("/feed/feed.xml", get(atom_handler))
        .route("/random", get(random_handler))
        .route("/post/{slug}/raw.md", get(raw_markdown_handler))
        .route("/sitemap.xml", get(sitemap_handler))
        .nest_service("/pkg", ServeDir::new(packages))
        .nest_service("/public", ServeDir::new(root))
        .nest_service("/public/fonts", fonts.clone())
        .nest_service("/fonts", fonts)
        // Before the layers, which only apply to what is there already.
        .fallback(
            file_and_error_handler::<AppState, _>(shell).layer(from_fn(redirect_trailing_slash)),
        )
        // The last layer sees a request first.
        .layer(from_fn_with_state(RateLimits::default(), limit_requests))
        .layer(from_fn(redirect_www))
        .layer(
            // At this level, so that errors in the log name their request.
            TraceLayer::new_for_http().make_span_with(DefaultMakeSpan::new().level(Level::INFO)),
        )
        .layer(CompressionLayer::new().compress_when(
            // Some feed readers don't understand compressed answers.
            DefaultPredicate::new().and(NotForContentType::new("application/rss+xml")),
        ))
        .layer(from_fn_with_state(ready, wait_for_database))
        .route("/health", get(health))
        .layer(from_fn_with_state(is_production, security_headers))
        .with_state(state)
}

/// GET /health: whether the process runs. `/ready` also needs the database.
async fn health() -> Json<Value> {
    Json(json!({
        "status": "healthy",
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "service": "blog-api"
    }))
}

async fn wait_for_database(State(ready): State<Ready>, request: Request, next: Next) -> Response {
    if ready.load(Ordering::Acquire) {
        return next.run(request).await;
    }
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::RETRY_AFTER, "5")],
        "The site is starting up. Try again in a few seconds.",
    )
        .into_response()
}

/// Lets browsers keep a font. Its file never changes under the same name.
async fn cache_for_a_month(mut response: Response) -> Response {
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=2592000"),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::db::Database;
    use axum::body::Body;
    use leptos::config::LeptosOptions;
    use surrealdb::Surreal;
    use tower::ServiceExt as _;

    /// The site without a database, with the repository's own files.
    fn site(ready: bool, is_production: bool) -> Router {
        let state = AppState {
            db: Database::new(Surreal::init()),
            leptos_options: LeptosOptions::builder()
                .output_name("blog")
                .site_root("../public")
                .build(),
        };
        router(state, Arc::new(AtomicBool::new(ready)), is_production)
    }

    async fn send(site: &Router, method: &str, path: &str) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "alexthola.com")
            .body(Body::empty())
            .unwrap();
        site.clone().oneshot(request).await.unwrap()
    }

    fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
        response.headers().get(name)?.to_str().ok()
    }

    #[tokio::test]
    async fn only_health_answers_before_the_database_does() {
        let starting = site(false, true);
        assert_eq!(send(&starting, "GET", "/health").await.status(), 200);
        for path in ["/ready", "/", "/no-such-page"] {
            let response = send(&starting, "GET", path).await;
            assert_eq!(response.status(), 503, "{path}");
            assert_eq!(header(&response, "retry-after"), Some("5"));
            assert_eq!(header(&response, "x-frame-options"), Some("DENY"));
        }
        assert_eq!(send(&site(true, true), "GET", "/ready").await.status(), 200);
    }

    #[tokio::test]
    async fn every_answer_has_the_security_headers() {
        let production = site(true, true);
        for (path, status) in [
            ("/about", 200),
            ("/no-such-page", 404),
            ("/activity", 308),
            ("/health", 200),
        ] {
            let response = send(&production, "GET", path).await;
            assert_eq!(response.status(), status, "{path}");
            assert_eq!(header(&response, "x-frame-options"), Some("DENY"), "{path}");
            let policy = header(&response, "content-security-policy").unwrap();
            assert!(!policy.contains("'unsafe-eval'"), "{policy}");
            assert!(policy.contains("script-src 'self'"), "{policy}");
            assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
            let sniffing = header(&response, "x-content-type-options");
            assert_eq!(sniffing, Some("nosniff"), "{path}");
            assert_eq!(
                header(&response, "strict-transport-security"),
                Some("max-age=31536000"),
                "this host only"
            );
        }
        let response = send(&site(true, false), "GET", "/about").await;
        assert_eq!(header(&response, "strict-transport-security"), None);
        assert!(header(&response, "content-security-policy").is_some());
    }

    #[tokio::test]
    async fn addresses_without_a_page_count_against_the_limit() {
        let site = site(true, true);
        for _ in 0..100 {
            assert_eq!(send(&site, "GET", "/no-such-page").await.status(), 404);
        }
        let response = send(&site, "GET", "/no-such-page").await;
        assert_eq!(response.status(), 429);
        assert!(header(&response, "retry-after").is_some());
        assert_eq!(header(&response, "x-frame-options"), Some("DENY"));
        let file = send(&site, "GET", "/public/favicon.svg").await;
        assert_eq!(file.status(), 200, "files don't count");
        assert_eq!(send(&site, "GET", "/health").await.status(), 200);
    }

    #[tokio::test]
    async fn messages_have_a_limit_of_their_own() {
        let site = site(true, true);
        for _ in 0..10 {
            assert_ne!(send(&site, "POST", "/api/contact").await.status(), 429);
        }
        assert_eq!(send(&site, "POST", "/api/contact").await.status(), 429);
        assert_eq!(send(&site, "GET", "/about").await.status(), 200);
    }

    #[tokio::test]
    async fn moved_endpoints_keep_the_method_and_body() {
        let site = site(true, true);
        for (from, to) in MOVED_ENDPOINTS {
            let response = send(&site, "POST", from).await;
            assert_eq!(response.status(), 307, "{from}");
            assert_eq!(header(&response, "location"), Some(to));
        }
    }

    #[tokio::test]
    async fn www_is_left_out_of_addresses() {
        let request = Request::builder()
            .uri("/archive?tag=a")
            .header("host", "www.alexthola.com")
            .body(Body::empty())
            .unwrap();
        let response = site(true, true).oneshot(request).await.unwrap();
        assert_eq!(response.status(), 301);
        assert_eq!(
            header(&response, "location"),
            Some("https://alexthola.com/archive?tag=a")
        );
    }

    #[tokio::test]
    async fn fonts_are_cached_and_missing_ones_are_not() {
        let site = site(true, true);
        let font = "atkinson-hyperlegible-next.woff2";
        for folder in ["/fonts", "/public/fonts"] {
            let found = send(&site, "GET", &format!("{folder}/{font}")).await;
            assert_eq!(found.status(), 200, "{folder}");
            assert_eq!(
                header(&found, "cache-control"),
                Some("public, max-age=2592000")
            );
            let missing = send(&site, "GET", &format!("{folder}/nope.woff2")).await;
            assert_eq!(missing.status(), 404);
            assert_eq!(header(&missing, "cache-control"), None);
        }
    }
}

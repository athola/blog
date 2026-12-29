//! This module provides Axum middlewares that redirect "www" to non-"www" URLs,
//! and addresses with a slash at the end to those without.
//!
//! It ensures that requests to `www.yourdomain.com` are permanently redirected
//! to `yourdomain.com`, improving SEO and providing a consistent user experience.

use axum::{
    body::Body,
    http::{Request, Response, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse as _, Redirect},
};

/// An Axum middleware that redirects "www" subdomains to their non-"www" counterparts.
///
/// If a request's `Host` header starts with "www.", this middleware constructs a
/// new URI with the "www." prefix removed and issues a `301 Moved Permanently`
/// redirect. Otherwise, it passes the request to the next middleware in the stack.
///
/// # Arguments
///
/// * `req` - The incoming `Request`.
/// * `next` - The `Next` middleware in the stack.
///
/// # Returns
///
/// A `Result` containing either the `Response` (a redirect or the next handler's response)
/// or an `Axum` `StatusCode` if an unrecoverable error occurs during processing.
pub async fn redirect_www(req: Request<Body>, next: Next) -> Result<Response<Body>, StatusCode> {
    // Extract the host header and check if it starts with "www.".
    if let Some(host) = req.headers().get("host")
        && let Ok(host) = host.to_str()
        && host.starts_with("www.")
    {
        let new_host = host.trim_start_matches("www.");
        // If a path and query exist, construct the new URI for redirection.
        if let Some(path_query) = req.uri().path_and_query() {
            let new_uri = format!("https://{}{}", new_host, path_query.as_str(),);
            // Create a 301 Moved Permanently response.
            let response = Response::builder()
                .status(StatusCode::MOVED_PERMANENTLY)
                .header("location", new_uri)
                .body(Body::empty())
                .unwrap(); // `unwrap()` is safe here as `Body::empty()` is valid.
            return Ok(response);
        }
    }
    // If no "www." prefix or no path/query, proceed to the next middleware.
    Ok(next.run(req).await)
}

/// Sends an address nothing answers, such as `/archive/`, to the one without
/// the slash at the end.
pub async fn redirect_trailing_slash(req: Request<Body>, next: Next) -> Response<Body> {
    match without_trailing_slash(req.uri()) {
        Some(address) => Redirect::permanent(&address).into_response(),
        None => next.run(req).await,
    }
}

fn without_trailing_slash(uri: &Uri) -> Option<String> {
    let path = uri.path().strip_suffix('/')?.trim_end_matches('/');
    // Browsers take these for the address of another site.
    if path.is_empty() || path.starts_with("//") || path.starts_with("/\\") {
        return None;
    }
    Some(match uri.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_on_this_site_lose_their_slash() {
        let redirect = |address: &str| {
            Uri::builder()
                .path_and_query(address)
                .build()
                .ok()
                .and_then(|uri| without_trailing_slash(&uri))
        };
        assert_eq!(redirect("/archive/").as_deref(), Some("/archive"));
        assert_eq!(
            redirect("/archive//?q=a/").as_deref(),
            Some("/archive?q=a/")
        );
        for address in ["/", "//", "/archive", "//example.com/", "/\\example.com/"] {
            assert_eq!(redirect(address), None, "{address}");
        }
    }
}

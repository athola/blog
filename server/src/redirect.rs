//! Redirects from "www" to the site's own name, and from addresses with a slash
//! at the end to those without.

use axum::{
    body::Body,
    http::{Request, Response, StatusCode, Uri, header},
    middleware::Next,
    response::{IntoResponse as _, Redirect},
};

/// Sends "www" visitors to the same address without it.
pub async fn redirect_www(req: Request<Body>, next: Next) -> Response<Body> {
    let host = req.headers().get(header::HOST);
    let bare = host.and_then(|host| host.to_str().ok()?.strip_prefix("www."));
    match (bare, req.uri().path_and_query()) {
        (Some(host), Some(path)) => {
            let address = format!("https://{host}{path}");
            (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, address)]).into_response()
        }
        _ => next.run(req).await,
    }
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

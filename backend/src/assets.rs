//! Compile-time embedded SPA asset server with SPA fallback and standalone SVG CSP isolation.
use axum::{
    body::Body,
    http::{HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use bytes::Bytes;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

pub use embedded::CURRICULUM_JSON;

const IMMUTABLE_CACHE: &str = "public, max-age=31536000, immutable";
const NO_CACHE: &str = "no-cache";
const NO_STORE: &str = "no-store";
const SVG_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

pub fn has_index_html() -> bool {
    lookup_embedded("index.html").is_some()
}

fn lookup_embedded(path: &str) -> Option<&'static [u8]> {
    embedded::EMBEDDED_DIST
        .binary_search_by_key(&path, |(name, _)| *name)
        .ok()
        .map(|idx| embedded::EMBEDDED_DIST[idx].1)
}

/// Serve embedded frontend assets and fall back to `index.html` only for extensionless SPA routes.
pub async fn serve_embedded(method: Method, uri: Uri) -> Response {
    serve_with_lookup(method, uri.path(), lookup_embedded)
}

fn serve_with_lookup<F>(method: Method, raw_path: &str, lookup: F) -> Response
where
    F: Fn(&str) -> Option<&'static [u8]>,
{
    if method != Method::GET && method != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [
                (header::ALLOW, HeaderValue::from_static("GET, HEAD")),
                (header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE)),
            ],
            "Method Not Allowed",
        )
            .into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    if !is_safe_asset_path(trimmed) {
        return not_found();
    }

    let target = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };

    if let Some(bytes) = lookup(target) {
        return asset_response(&method, target, bytes);
    }

    // Never return HTML for missing JS/CSS/font/icon assets under `X-Content-Type-Options: nosniff`.
    let last_segment = target.rsplit('/').next().unwrap_or(target);
    if last_segment.contains('.') {
        return not_found();
    }

    if let Some(index_bytes) = lookup("index.html") {
        return asset_response(&method, "index.html", index_bytes);
    }

    not_found()
}

fn is_safe_asset_path(path: &str) -> bool {
    !path.contains('\\') && !path.contains('\0') && !path.split('/').any(|seg| seg == "..")
}

fn content_type_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "png" => "image/png",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn cache_control_for(path: &str) -> &'static str {
    if path.starts_with("assets/") {
        IMMUTABLE_CACHE
    } else {
        NO_CACHE
    }
}

fn asset_response(method: &Method, path: &str, bytes: &'static [u8]) -> Response {
    let body = if *method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(Bytes::from_static(bytes))
    };

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type_for(path))
        .header(header::CACHE_CONTROL, cache_control_for(path));

    if path.ends_with(".svg") {
        builder = builder.header("content-security-policy", HeaderValue::from_static(SVG_CSP));
    }

    builder.body(body).unwrap_or_else(|_| not_found())
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE)),
        ],
        "Not Found",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_lookup(path: &str) -> Option<&'static [u8]> {
        match path {
            "index.html" => Some(b"<!doctype html><title>LingoLevel</title>"),
            "favicon.svg" => Some(b"<svg></svg>"),
            "assets/app-123.js" => Some(b"console.log(1)"),
            _ => None,
        }
    }

    #[test]
    fn serves_exact_assets_sandboxes_svgs_and_protects_nosniff_extensions() {
        let root = serve_with_lookup(Method::GET, "/", fake_lookup);
        assert_eq!(root.status(), StatusCode::OK);
        assert_eq!(
            root.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );
        assert_eq!(root.headers()[header::CACHE_CONTROL], NO_CACHE);

        let js = serve_with_lookup(Method::GET, "/assets/app-123.js", fake_lookup);
        assert_eq!(js.status(), StatusCode::OK);
        assert_eq!(js.headers()[header::CACHE_CONTROL], IMMUTABLE_CACHE);

        let svg = serve_with_lookup(Method::GET, "/favicon.svg", fake_lookup);
        assert_eq!(svg.status(), StatusCode::OK);
        assert_eq!(svg.headers()["content-security-policy"], SVG_CSP);

        let missing_js = serve_with_lookup(Method::GET, "/assets/missing.js", fake_lookup);
        assert_eq!(missing_js.status(), StatusCode::NOT_FOUND);

        let spa_route = serve_with_lookup(Method::GET, "/learning/route", fake_lookup);
        assert_eq!(spa_route.status(), StatusCode::OK);
        assert_eq!(
            spa_route.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );

        let traversal = serve_with_lookup(Method::GET, "/../secret", fake_lookup);
        assert_eq!(traversal.status(), StatusCode::NOT_FOUND);

        let wrong_method = serve_with_lookup(Method::POST, "/", fake_lookup);
        assert_eq!(wrong_method.status(), StatusCode::METHOD_NOT_ALLOWED);
    }
}

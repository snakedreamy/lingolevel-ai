#![forbid(unsafe_code)]

mod assets;
mod config;
mod fill_blank;
mod lessons;
mod limiter;
mod prompts;
mod provider;
mod routes;

use axum::{
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use config::Config;
use lessons::Lessons;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    process::ExitCode,
    time::Duration,
};

const APP_CSP: &str = concat!(
    "default-src 'self'; ",
    "script-src 'self'; ",
    "style-src 'self'; ",
    "img-src 'self' data:; ",
    "font-src 'self'; ",
    "connect-src 'self'; ",
    "media-src 'self' blob: data:; ",
    "manifest-src 'self'; ",
    "object-src 'none'; ",
    "base-uri 'none'; ",
    "frame-ancestors 'none'; ",
    "form-action 'self'"
);

/// Allow same-origin microphone (speech practice) and clipboard-write (copy actions) while
/// disabling unused hardware and tracking capabilities.
const PERMISSIONS_POLICY: &str = concat!(
    "camera=(), geolocation=(), usb=(), serial=(), bluetooth=(), payment=(), ",
    "microphone=(self), clipboard-write=(self)"
);

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if let Some(arg) = args.next() {
        return match arg.as_str() {
            "--version" | "-V" => {
                println!(
                    "lingolevel {} ({})",
                    env!("CARGO_PKG_VERSION"),
                    env!("LINGOLEVEL_BUILD_COMMIT")
                );
                ExitCode::SUCCESS
            }
            "--healthcheck" => match run_healthcheck() {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("healthcheck failed: {err}");
                    ExitCode::FAILURE
                }
            },
            other => {
                eprintln!(
                    "Unknown argument `{other}`. Supported flags: `--version` (`-V`) or `--healthcheck`"
                );
                ExitCode::FAILURE
            }
        };
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("LingoLevel could not initialize runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    match runtime.block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("LingoLevel could not start: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_healthcheck() -> Result<(), String> {
    let port = config::configured_port()?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let timeout = Duration::from_secs(3);
    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .map_err(|e| format!("write: {e}"))?;
    let mut buf = [0_u8; 256];
    let n = stream.read(&mut buf).map_err(|e| format!("read: {e}"))?;
    let head = std::str::from_utf8(&buf[..n]).unwrap_or("");
    if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(String::from("unexpected HTTP status"))
    }
}

async fn healthz() -> Response {
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        "ok",
    )
        .into_response()
}

async fn run() -> Result<(), String> {
    let config = Config::load()?;
    let bind = config.bind;
    let provider = config.public.provider.clone();
    if !assets::has_index_html() {
        return Err(String::from(
            "embedded frontend assets are missing; run `npm ci && npm run build` before compiling `lingolevel`",
        ));
    }
    let lessons = Lessons::from_json(assets::CURRICULUM_JSON)?;
    let app = routes::create(config, lessons)
        .route("/healthz", get(healthz))
        .fallback(assets::serve_embedded)
        .layer(middleware::from_fn(security_headers));
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|error| format!("cannot bind {bind}: {error}"))?;
    println!(
        "LingoLevel {} ({}) [provider={provider}] listening on http://{bind}",
        env!("CARGO_PKG_VERSION"),
        env!("LINGOLEVEL_BUILD_COMMIT")
    );
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await
    .map_err(|_| String::from("HTTP server stopped unexpectedly"))
}

/// Apply strict same-origin headers; preserve standalone SVG sandbox CSP when already attached.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry("content-security-policy")
        .or_insert(HeaderValue::from_static(APP_CSP));
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static(PERMISSIONS_POLICY),
    );
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    response
}

/// Honor terminal interrupts and the termination signal sent by container runtimes.
async fn shutdown() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => (),
            _ = terminate.recv() => (),
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

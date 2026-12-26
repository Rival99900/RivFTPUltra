//! Development only, never shipped. Serves the built interface and the engine on 127.0.0.1,
//! so the real screens can be tested in a browser against real servers.

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{StatusCode, Uri, header};
use axum::middleware::{Next, from_fn};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::{Stream, StreamExt};
use rivftp_core::App;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

#[derive(Clone)]
struct Bridge {
    app: Arc<App>,
    events: broadcast::Sender<String>,
}

#[derive(Deserialize)]
struct Call {
    name: String,
    args: Value,
}

/// Only JSON is accepted, which a page from another site cannot send without permission.
async fn call(State(bridge): State<Bridge>, Json(call): Json<Call>) -> Response {
    match bridge.app.call(&call.name, call.args).await {
        Ok(value) => Json(value).into_response(),
        Err(error) => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!(error))).into_response(),
    }
}

async fn events(State(bridge): State<Bridge>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(bridge.events.subscribe());
    let stream = stream.filter_map(|item| async move { item.ok().map(|text| Ok(Event::default().data(text))) });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// A site that points its own name at this computer is not let in.
async fn only_from_here(request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST).and_then(|value| value.to_str().ok()).unwrap_or_default();
    match host.split(':').next() {
        Some("127.0.0.1" | "localhost") => next.run(request).await,
        _ => StatusCode::FORBIDDEN.into_response(),
    }
}

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() || path.contains("..") { "index.html" } else { path };
    let kind = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    match tokio::fs::read(format!("dist/{path}")).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[tokio::main]
async fn main() {
    let (events_out, _) = broadcast::channel(4096);
    let sender = events_out.clone();
    let app = App::new(
        App::default_dir(),
        Arc::new(move |name, data| {
            sender.send(json!({ "name": name, "data": data }).to_string()).ok();
        }),
    );
    let port = std::env::var("RIVFTP_BRIDGE_PORT").ok().and_then(|port| port.parse().ok()).unwrap_or(4180_u16);
    let router = Router::new()
        .route("/call", post(call))
        .route("/events", get(events))
        .fallback(get(page))
        .layer(from_fn(only_from_here))
        .with_state(Bridge { app, events: events_out });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("the port is free");
    println!("RivFTPUltra bridge on http://127.0.0.1:{port}");
    axum::serve(listener, router).await.expect("the bridge runs");
}

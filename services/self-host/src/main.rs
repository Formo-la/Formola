#![forbid(unsafe_code)]
use axum::{
    Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, Request},
    response::{IntoResponse, Response},
    routing::post,
};
use formola_self_host::{Fault, HEADER, PAGE, Result, native};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, Semaphore};
#[derive(Clone)]
struct Session {
    db: Arc<Mutex<rusqlite::Connection>>,
    capacity: Arc<Semaphore>,
}
fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| Fault::Storage)
}
fn header(h: &HeaderMap, name: &str) -> Result<String> {
    if h.get_all(name).iter().count() > 1 {
        return Err(Fault::Invalid);
    }
    h.get(name)
        .map(|x| x.to_str().map(str::to_owned).map_err(|_| Fault::Invalid))
        .unwrap_or(Ok(String::new()))
}
async fn serve(State(s): State<Session>, Path(op): Path<String>, req: Request<Body>) -> Response {
    let result = tokio::time::timeout(Duration::from_secs(10), respond(s, op, req))
        .await
        .unwrap_or(Err(Fault::Storage));
    let (status, content, bytes) = match result {
        Ok(b) => (200, "application/octet-stream", b),
        Err(e) => (e.status().0, "application/json", e.body()),
    };
    (
        axum::http::StatusCode::from_u16(status)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        [("Content-Type", content), ("Cache-Control", "no-store")],
        bytes,
    )
        .into_response()
}
async fn respond(s: Session, op: String, req: Request<Body>) -> Result<Vec<u8>> {
    let permit = s.capacity.try_acquire_owned().map_err(|_| Fault::Rate(1))?;
    let headers = req.headers();
    if req.uri().path().strip_prefix("/v1/") != Some(op.as_str())
        || req.uri().query().is_some()
        || headers.contains_key("content-encoding")
        || headers.contains_key("origin")
        || header(headers, "content-type")? != "application/octet-stream"
    {
        return Err(Fault::Invalid);
    }
    let bearer = header(headers, "authorization")?
        .strip_prefix("Bearer ")
        .unwrap_or_default()
        .to_owned();
    let ticket = header(headers, "x-formola-ticket")?;
    let limit = if op == "enroll" {
        HEADER
    } else {
        4 + HEADER + PAGE
    };
    let data = axum::body::to_bytes(req.into_body(), limit)
        .await
        .map_err(|_| Fault::Capacity)?;
    // Every authenticated request already needs a SQLite write transaction
    // for quota accounting. Wait inside the deadline before scheduling work.
    let mut db = s.db.lock_owned().await;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        native::request(&mut db, &op, &data, &bearer, &ticket, now()?)
    })
    .await
    .map_err(|_| Fault::Storage)?
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", e.status().1);
            std::process::ExitCode::FAILURE
        }
    }
}
async fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or(Fault::Invalid)?;
    let path = PathBuf::from(args.next().ok_or(Fault::Invalid)?);
    let target = args.next().ok_or(Fault::Invalid)?;
    if args.next().is_some() {
        return Err(Fault::Invalid);
    }
    let mut db = native::open(&path)?;
    match &*mode {
        "serve" => {
            let addr: SocketAddr = target.parse().map_err(|_| Fault::Invalid)?;
            if !addr.ip().is_loopback() {
                return Err(Fault::Denied);
            }
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .map_err(|_| Fault::Storage)?;
            let router = Router::new()
                .route("/v1/{op}", post(serve))
                .with_state(Session {
                    db: Arc::new(Mutex::new(db)),
                    capacity: Arc::new(Semaphore::new(8)),
                });
            axum::serve(listener, router)
                .await
                .map_err(|_| Fault::Storage)
        }
        "backup" => {
            let dest = PathBuf::from(target);
            std::fs::File::create_new(&dest).map_err(|_| Fault::Storage)?;
            db.backup("main", dest, None::<fn(rusqlite::backup::Progress)>)
                .map_err(|_| Fault::Storage)
        }
        _ => {
            println!("{}", native::issue(&mut db, &target, &mode, now()?)?);
            Ok(())
        }
    }
}

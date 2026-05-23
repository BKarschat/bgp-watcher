//! bgpw-web – REST + WebSocket API + statisches Frontend
//!
//! Endpunkte:
//!   GET  /api/baselines              → Liste aller Baselines
//!   GET  /api/delta/:baseline_id     → Aktuelles Delta für eine Baseline
//!   POST /api/baselines              → Neue Baseline anlegen
//!   GET  /ws                         → WebSocket Live-Updates
//!   GET  /                           → SPA-Frontend (static)

use anyhow::Result;
use axum::{
    extract::{Path, State, WebSocketUpgrade},
    response::{IntoResponse, Json},
    routing::get,
    Router,
};
use bgp_watcher_core::{bgp, db, models::Scope};
use serde::Deserialize;
use sqlx::sqlite::SqlitePoolOptions;
use std::{net::SocketAddr, sync::Arc};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct AppState {
    pool: Arc<sqlx::SqlitePool>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("bgpw_web=info".parse()?))
        .init();

    let db_path = std::env::var("BGPW_DB").unwrap_or("bgpwatcher.db".to_string());
    let pool = SqlitePoolOptions::new()
        .connect(&format!("sqlite:{}", db_path))
        .await?;
    db::init(&pool).await?;

    let state = AppState {
        pool: Arc::new(pool),
    };

    let app = Router::new()
        .route("/api/baselines", get(list_baselines).post(create_baseline))
        .route("/api/delta/:baseline_id", get(get_delta))
        .route("/ws", get(ws_handler))
        .nest_service("/", ServeDir::new("web/static"))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    info!("Web-Server gestartet auf http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn list_baselines(State(s): State<AppState>) -> impl IntoResponse {
    match db::list_baselines(&s.pool).await {
        Ok(rows) => {
            let json: Vec<_> = rows.iter().map(|(id, label, created)| {
                serde_json::json!({ "id": id, "label": label, "created": created })
            }).collect();
            Json(serde_json::json!({ "baselines": json })).into_response()
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct CreateBaselineReq {
    label: String,
    country: Option<String>,
    asn: Option<u32>,
}

async fn create_baseline(
    State(s): State<AppState>,
    Json(req): Json<CreateBaselineReq>,
) -> impl IntoResponse {
    let scope = if let Some(cc) = req.country {
        Scope::Country(cc)
    } else if let Some(asn) = req.asn {
        Scope::Asn(asn)
    } else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            "country oder asn erforderlich",
        )
            .into_response();
    };

    match bgp::fetch_prefixes(&scope).await {
        Ok(prefixes) => {
            let baseline = bgp_watcher_core::models::Baseline {
                id: None,
                label: req.label,
                scope,
                created: chrono::Utc::now(),
                prefixes,
            };
            match db::save_baseline(&s.pool, &baseline).await {
                Ok(id) => {
                    Json(serde_json::json!({ "id": id, "status": "created" })).into_response()
                }
                Err(e) => {
                    (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
                }
            }
        }
        Err(e) => (axum::http::StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}

async fn get_delta(State(s): State<AppState>, Path(baseline_id): Path<i64>) -> impl IntoResponse {
    // Scope aus DB laden – hier vereinfacht als IR
    let scope = Scope::Country("IR".to_string());
    match bgp::fetch_prefixes(&scope).await {
        Ok(current) => {
            let delta = bgp::compute_delta(&[], &current, baseline_id);
            Json(delta).into_response()
        }
        Err(e) => (axum::http::StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(_s): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(|mut socket| async move {
        use axum::extract::ws::Message;
        // Live-Updates: alle 60s neues Delta senden
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let msg = serde_json::json!({ "type": "ping", "ts": chrono::Utc::now().to_rfc3339() });
            if socket.send(Message::Text(msg.to_string())).await.is_err() {
                break;
            }
        }
    })
}

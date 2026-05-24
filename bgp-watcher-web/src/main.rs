// bgpw-web – REST + WebSocket API + statisches Frontend
//
//
//   GET    /api/baselines              → Liste aller Baselines
//   POST   /api/baselines              → Neue Baseline anlegen
//   GET    /api/delta/:baseline_id     → Aktuelles Delta für eine Baseline
//
//   GET    /api/countries              → Alle Länder mit Monitoring-Status (für Karte)
//   GET    /api/countries/:cc          → Details zu einem Land (ASNs, Präfixe, Jobs, Deltas)
//
//   GET    /api/jobs                   → Alle Daemon-Jobs
//   POST   /api/jobs                   → Neuen Job anlegen
//   DELETE /api/jobs/:id               → Job stoppen/löschen
//
//   POST   /api/export                 → Offline-Bundle exportieren (JSON)
//   POST   /api/import                 → Offline-Bundle importieren
//
//   GET    /ws                         → WebSocket Live-Updates
//   GET    /                           → SPA-Frontend (static)

use anyhow::Result;
use axum::{
    extract::{Path, State, WebSocketUpgrade},
    response::{IntoResponse, Json},
    routing::{delete, get, post},
    Router,
};
use bgp_watcher_core::{bgp, config::load_config, db, models::Scope};
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, sync::Arc};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tracing::info;
use tracing_subscriber::EnvFilter;

// ---------------------------------------------------------------------------
// AppState
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct AppState {
    pool: Arc<sqlx::SqlitePool>,
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("bgpw_web=info".parse()?))
        .init();

    let config = load_config();
    let pool = bgp_watcher_core::db::create_pool(&config.database.path).await?;

    // Fehlende Tabellen anlegen (idempotent – läuft auch auf bestehender DB)
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS jobs (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            scope       TEXT NOT NULL,
            job_type    TEXT NOT NULL DEFAULT 'daemon',
            interval    TEXT NOT NULL DEFAULT '15 min',
            state       TEXT NOT NULL DEFAULT 'running',
            baseline_id INTEGER,
            name        TEXT NOT NULL,
            created_at  TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await?;

    let state = AppState {
        pool: Arc::new(pool),
    };

    let app = Router::new()
        // Bestehende Routen – unverändert
        .route("/api/baselines", get(list_baselines).post(create_baseline))
        .route("/api/delta/:baseline_id", get(get_delta))
        // Neue Karten-Routen
        .route("/api/countries", get(list_countries))
        .route("/api/countries/:cc", get(get_country))
        // Job-Verwaltung
        .route("/api/jobs", get(list_jobs).post(create_job))
        .route("/api/jobs/:id", delete(delete_job))
        // Import / Export
        .route("/api/export", post(export_bundle))
        .route("/api/import", post(import_bundle))
        // WebSocket
        .route("/ws", get(ws_handler))
        // Statisches Frontend
        .nest_service("/", ServeDir::new("static"))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    info!("Web-Server gestartet auf http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Bestehende Handler
// ---------------------------------------------------------------------------

async fn list_baselines(State(s): State<AppState>) -> impl IntoResponse {
    match db::list_baselines(&s.pool).await {
        Ok(rows) => {
            let json: Vec<_> = rows
                .iter()
                .map(|(id, label, created, scope)| {
                    serde_json::json!({
                        "id": id,
                        "label": label,
                        "created": created,
                        "scope": scope
                    })
                })
                .collect();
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
    // Scope aus DB laden statt hardcoded
    let scope_json: Option<String> = sqlx::query_scalar("SELECT scope FROM baselines WHERE id = ?")
        .bind(baseline_id)
        .fetch_optional(&*s.pool)
        .await
        .unwrap_or(None);

    let scope = match scope_json {
        Some(json) => {
            serde_json::from_str::<Scope>(&json).unwrap_or(Scope::Country("DE".to_string()))
        }
        None => {
            return (axum::http::StatusCode::NOT_FOUND, "Baseline nicht gefunden").into_response()
        }
    };

    match bgp::fetch_prefixes(&scope).await {
        Ok(current) => {
            let delta = bgp::compute_delta(&[], &current, baseline_id);
            Json(delta).into_response()
        }
        Err(e) => (axum::http::StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}

// ---------------------------------------------------------------------------
// Neue Handler: Countries
// ---------------------------------------------------------------------------

/// GET /api/countries
/// Liefert alle Länder für die Karte mit aggregiertem Status.
async fn list_countries(State(s): State<AppState>) -> impl IntoResponse {
    // Alle Baselines laden und nach Country-Scope gruppieren
    let rows = sqlx::query_as::<_, (i64, String, String, String)>(
        "SELECT id, label, scope, created FROM baselines ORDER BY created DESC",
    )
    .fetch_all(&*s.pool)
    .await;

    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
        }
    };

    // Jobs laden
    let jobs = sqlx::query_as::<_, (i64, String, String)>("SELECT id, scope, state FROM jobs")
        .fetch_all(&*s.pool)
        .await
        .unwrap_or_default();

    // Deltas laden
    let deltas = sqlx::query_as::<_, (i64, i64, String)>(
        "SELECT id, baseline_id, computed_at FROM deltas ORDER BY computed_at DESC",
    )
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    // Länder aggregieren
    let mut countries: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();

    for (id, label, scope_json, created) in &rows {
        let scope: Scope = match serde_json::from_str(scope_json) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let cc = match &scope {
            Scope::Country(cc) => cc.clone(),
            Scope::Asn(asn) => format!("AS{}", asn),
            Scope::Prefix(net) => net.to_string(),
        };

        let has_daemon = jobs
            .iter()
            .any(|(_, s, state)| s == &cc && state == "running");
        let delta_count = deltas.iter().filter(|(_, bid, _)| bid == id).count();

        let status = if has_daemon && delta_count > 5 {
            "alert"
        } else if has_daemon {
            "active"
        } else {
            "baseline"
        };

        countries.entry(cc.clone()).or_insert_with(|| {
            serde_json::json!({
                "cc": cc,
                "status": status,
                "baseline": true,
                "daemon": has_daemon,
                "baseline_id": id,
                "label": label,
                "created": created,
                "delta_count": delta_count,
            })
        });
    }

    Json(serde_json::json!({ "countries": countries })).into_response()
}

/// GET /api/countries/:cc
/// Liefert Details zu einem Land: Baselines, Jobs, Deltas, Präfixe.
async fn get_country(State(s): State<AppState>, Path(cc): Path<String>) -> impl IntoResponse {
    let cc_upper = cc.to_uppercase();
    let scope_pattern = format!("%{}%", cc_upper);

    // Baselines für dieses Land
    let baselines = sqlx::query_as::<_, (i64, String, String, String)>(
        "SELECT id, label, scope, created FROM baselines WHERE scope LIKE ? ORDER BY created DESC",
    )
    .bind(&scope_pattern)
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    if baselines.is_empty() {
        return (
            axum::http::StatusCode::NOT_FOUND,
            format!("Kein Monitoring für {}", cc_upper),
        )
            .into_response();
    }

    // Neueste Baseline → Präfixe extrahieren
    let (latest_id, latest_label, _, latest_created) = &baselines[0];
    let prefixes: Vec<String> = sqlx::query_scalar("SELECT data FROM baselines WHERE id = ?")
        .bind(latest_id)
        .fetch_optional(&*s.pool)
        .await
        .unwrap_or(None)
        .and_then(|data: String| serde_json::from_str::<Vec<String>>(&data).ok())
        .unwrap_or_default();

    // Jobs für dieses Land
    let jobs = sqlx::query_as::<_, (i64, String, String, String, String)>(
        "SELECT id, scope, job_type, state, name FROM jobs WHERE scope = ?",
    )
    .bind(&cc_upper)
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    // Deltas für neueste Baseline
    let deltas = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT id, computed_at, data FROM deltas WHERE baseline_id = ? ORDER BY computed_at DESC LIMIT 10",
    )
    .bind(latest_id)
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    Json(serde_json::json!({
        "cc": cc_upper,
        "latest_baseline": {
            "id": latest_id,
            "label": latest_label,
            "created": latest_created,
            "prefix_count": prefixes.len(),
            "prefixes": prefixes.iter().take(20).collect::<Vec<_>>(),
        },
        "baselines": baselines.iter().map(|(id, label, _, created)| serde_json::json!({
            "id": id, "label": label, "created": created
        })).collect::<Vec<_>>(),
        "jobs": jobs.iter().map(|(id, scope, jtype, state, name)| serde_json::json!({
            "id": id, "scope": scope, "type": jtype, "state": state, "name": name
        })).collect::<Vec<_>>(),
        "delta_count": deltas.len(),
        "deltas": deltas.iter().map(|(id, computed_at, _)| serde_json::json!({
            "id": id, "computed_at": computed_at
        })).collect::<Vec<_>>(),
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// Neue Handler: Jobs
// ---------------------------------------------------------------------------

/// GET /api/jobs
async fn list_jobs(State(s): State<AppState>) -> impl IntoResponse {
    let jobs = sqlx::query_as::<_, (i64, String, String, String, String, String, String)>(
        "SELECT id, scope, job_type, interval, state, name, created_at FROM jobs ORDER BY created_at DESC",
    )
    .fetch_all(&*s.pool)
    .await;

    match jobs {
        Ok(rows) => {
            let json: Vec<_> = rows
                .iter()
                .map(|(id, scope, jtype, interval, state, name, created_at)| {
                    serde_json::json!({
                        "id": id,
                        "scope": scope,
                        "type": jtype,
                        "interval": interval,
                        "state": state,
                        "name": name,
                        "created_at": created_at,
                    })
                })
                .collect();
            Json(serde_json::json!({ "jobs": json })).into_response()
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct CreateJobReq {
    scope: String,
    job_type: Option<String>,
    interval: Option<String>,
    name: String,
    baseline_id: Option<i64>,
}

/// POST /api/jobs
async fn create_job(State(s): State<AppState>, Json(req): Json<CreateJobReq>) -> impl IntoResponse {
    let now = chrono::Utc::now().to_rfc3339();
    let job_type = req.job_type.unwrap_or_else(|| "daemon".to_string());
    let interval = req.interval.unwrap_or_else(|| "15 min".to_string());

    let result = sqlx::query(
        "INSERT INTO jobs (scope, job_type, interval, state, baseline_id, name, created_at)
         VALUES (?, ?, ?, 'running', ?, ?, ?)",
    )
    .bind(&req.scope.to_uppercase())
    .bind(&job_type)
    .bind(&interval)
    .bind(req.baseline_id)
    .bind(&req.name)
    .bind(&now)
    .execute(&*s.pool)
    .await;

    match result {
        Ok(r) => Json(serde_json::json!({
            "id": r.last_insert_rowid(),
            "status": "created",
            "scope": req.scope.to_uppercase(),
            "type": job_type,
        }))
        .into_response(),
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// DELETE /api/jobs/:id
async fn delete_job(State(s): State<AppState>, Path(id): Path<i64>) -> impl IntoResponse {
    // Soft-delete: State auf 'stopped' setzen statt Zeile löschen
    let result = sqlx::query("UPDATE jobs SET state = 'stopped' WHERE id = ?")
        .bind(id)
        .execute(&*s.pool)
        .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            Json(serde_json::json!({ "id": id, "status": "stopped" })).into_response()
        }
        Ok(_) => (axum::http::StatusCode::NOT_FOUND, "Job nicht gefunden").into_response(),
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ---------------------------------------------------------------------------
// Neue Handler: Export / Import
// ---------------------------------------------------------------------------

/// POST /api/export
/// Erstellt ein JSON-Bundle mit allen Daten für Offline-Nutzung.
async fn export_bundle(State(s): State<AppState>) -> impl IntoResponse {
    let baselines = sqlx::query_as::<_, (i64, String, String, String, String)>(
        "SELECT id, label, scope, created, data FROM baselines ORDER BY created DESC",
    )
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    let snapshots = sqlx::query_as::<_, (i64, i64, String, String)>(
        "SELECT id, baseline_id, taken_at, data FROM snapshots ORDER BY taken_at DESC LIMIT 100",
    )
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    let deltas = sqlx::query_as::<_, (i64, i64, i64, String, String)>(
        "SELECT id, baseline_id, snapshot_id, computed_at, data FROM deltas ORDER BY computed_at DESC LIMIT 200",
    )
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    let jobs = sqlx::query_as::<_, (i64, String, String, String, String, String, String)>(
        "SELECT id, scope, job_type, interval, state, name, created_at FROM jobs",
    )
    .fetch_all(&*s.pool)
    .await
    .unwrap_or_default();

    let bundle = serde_json::json!({
        "manifest": {
            "version": "1.0.0",
            "exported_at": chrono::Utc::now().to_rfc3339(),
            "source": "bgp-watcher-web",
            "mode": "offline-bundle",
            "schema": ["baselines", "snapshots", "deltas", "jobs"]
        },
        "baselines": baselines.iter().map(|(id, label, scope, created, data)| serde_json::json!({
            "id": id, "label": label, "scope": scope, "created": created, "data": data
        })).collect::<Vec<_>>(),
        "snapshots": snapshots.iter().map(|(id, bid, taken_at, data)| serde_json::json!({
            "id": id, "baseline_id": bid, "taken_at": taken_at, "data": data
        })).collect::<Vec<_>>(),
        "deltas": deltas.iter().map(|(id, bid, sid, computed_at, data)| serde_json::json!({
            "id": id, "baseline_id": bid, "snapshot_id": sid, "computed_at": computed_at, "data": data
        })).collect::<Vec<_>>(),
        "jobs": jobs.iter().map(|(id, scope, jtype, interval, state, name, created_at)| serde_json::json!({
            "id": id, "scope": scope, "type": jtype, "interval": interval,
            "state": state, "name": name, "created_at": created_at
        })).collect::<Vec<_>>(),
    });

    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"bgpw-bundle-{}.json\"",
                chrono::Utc::now().format("%Y-%m-%d")
            ),
        )],
        Json(bundle),
    )
        .into_response()
}

#[derive(Deserialize)]
struct ImportBundleReq {
    mode: Option<String>, // "merge" (default) | "replace"
    baselines: Option<Vec<serde_json::Value>>,
    jobs: Option<Vec<serde_json::Value>>,
}

/// POST /api/import
/// Importiert ein Bundle in die lokale DB (merge oder replace).
async fn import_bundle(
    State(s): State<AppState>,
    Json(req): Json<ImportBundleReq>,
) -> impl IntoResponse {
    let mode = req.mode.unwrap_or_else(|| "merge".to_string());
    let mut imported_baselines = 0u64;
    let mut imported_jobs = 0u64;

    if mode == "replace" {
        let _ = sqlx::query("DELETE FROM jobs").execute(&*s.pool).await;
    }

    // Baselines importieren
    if let Some(baselines) = req.baselines {
        for b in &baselines {
            let label = b["label"].as_str().unwrap_or("imported");
            let scope = b["scope"].as_str().unwrap_or("{}");
            let created = b["created"].as_str().unwrap_or("");
            let data = b["data"].as_str().unwrap_or("[]");
            let r = sqlx::query(
                "INSERT OR IGNORE INTO baselines (label, scope, created, data) VALUES (?, ?, ?, ?)",
            )
            .bind(label)
            .bind(scope)
            .bind(created)
            .bind(data)
            .execute(&*s.pool)
            .await;
            if r.map(|r| r.rows_affected()).unwrap_or(0) > 0 {
                imported_baselines += 1;
            }
        }
    }

    // Jobs importieren
    if let Some(jobs) = req.jobs {
        for j in &jobs {
            let scope = j["scope"].as_str().unwrap_or("");
            let jtype = j["type"].as_str().unwrap_or("daemon");
            let interval = j["interval"].as_str().unwrap_or("15 min");
            let state = j["state"].as_str().unwrap_or("stopped");
            let name = j["name"].as_str().unwrap_or("imported-job");
            let created_at = j["created_at"].as_str().unwrap_or("");
            let r = sqlx::query(
                "INSERT INTO jobs (scope, job_type, interval, state, name, created_at) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(scope)
            .bind(jtype)
            .bind(interval)
            .bind(state)
            .bind(name)
            .bind(created_at)
            .execute(&*s.pool)
            .await;
            if r.map(|r| r.rows_affected()).unwrap_or(0) > 0 {
                imported_jobs += 1;
            }
        }
    }

    Json(serde_json::json!({
        "status": "ok",
        "mode": mode,
        "imported": {
            "baselines": imported_baselines,
            "jobs": imported_jobs,
        }
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// WebSocket Handler
// ---------------------------------------------------------------------------

async fn ws_handler(ws: WebSocketUpgrade, State(s): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(|mut socket| async move {
        use axum::extract::ws::Message;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;

            // Aktuelle Job-Anzahl als Live-Update senden
            let job_count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE state = 'running'")
                    .fetch_one(&*s.pool)
                    .await
                    .unwrap_or(0);

            let msg = serde_json::json!({
                "type": "heartbeat",
                "ts": chrono::Utc::now().to_rfc3339(),
                "active_jobs": job_count,
            });

            if socket.send(Message::Text(msg.to_string())).await.is_err() {
                break;
            }
        }
    })
}

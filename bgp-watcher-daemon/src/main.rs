//! bgpwd – BGP Watcher Daemon
//! Läuft als Hintergrundprozess, sammelt regelmäßig Snapshots
//! und stellt eine interne API für das Web-Frontend bereit.

use bgp_watcher_core::{
    collector::{run, CollectorConfig},
    config::{load_config, CollectorSettings},
    db,
    models::Scope,
};
use std::time::Duration;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // ── Schicht 1: Config-Datei ───────────────────────────────────────────────
    let config = load_config();

    // ── Schicht 2: Umgebungsvariablen überschreiben Config ───────────────────
    let db_path = std::env::var("BGPW_DB").unwrap_or(config.database.path.clone());

    let interval_s = std::env::var("BGPW_INTERVAL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(config.collector.interval_secs);

    let baseline_id = std::env::var("BGPW_BASELINE_ID")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(config.collector.baseline_id);

    // ── Pool + Baseline laden ─────────────────────────────────────────────────
    let pool = db::create_pool(&db_path).await?;

    let rows = db::list_baselines(&pool).await?;
    let row = rows
        .iter()
        .find(|(id, _, _, _)| *id == baseline_id)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Baseline {} nicht gefunden — erst mit 'bgpw baseline create' anlegen",
                baseline_id
            )
        })?;

    let scope: Scope = serde_json::from_str(&row.2)?;

    info!(
        "Daemon gestartet: db={} baseline={} scope={} interval={}s",
        db_path, baseline_id, scope, interval_s
    );

    let cfg = CollectorConfig {
        scope,
        interval: Duration::from_secs(interval_s),
        db_pool: pool,
        baseline_id,
    };
    run(cfg).await
}

//! bgpwd – BGP Watcher Daemon
//! Läuft als Hintergrundprozess, sammelt regelmäßig Snapshots
//! und stellt eine interne API für das Web-Frontend bereit.

use anyhow::Result;
use bgp_watcher_core::{collector::{CollectorConfig, run}, db, models::Scope};
use sqlx::sqlite::SqlitePoolOptions;
use std::time::Duration;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("bgpwd=info".parse()?))
        .init();

    let db_path = std::env::var("BGPW_DB").unwrap_or("bgpwatcher.db".to_string());
    let pool = SqlitePoolOptions::new()
        .connect(&format!("sqlite:{}", db_path))
        .await?;
    db::init(&pool).await?;

    let baseline_id: i64 = std::env::var("BGPW_BASELINE_ID")
        .unwrap_or("1".to_string())
        .parse()?;
    let interval_secs: u64 = std::env::var("BGPW_INTERVAL")
        .unwrap_or("300".to_string())
        .parse()?;
    let country = std::env::var("BGPW_COUNTRY").unwrap_or("IR".to_string());

    info!("Daemon gestartet: Land={}, Baseline={}, Intervall={}s",
          country, baseline_id, interval_secs);

    let cfg = CollectorConfig {
        scope:       Scope::Country(country),
        interval:    Duration::from_secs(interval_secs),
        db_pool:     pool,
        baseline_id,
    };
    run(cfg).await
}

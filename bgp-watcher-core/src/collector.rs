//! Hintergrund-Collector: läuft in regelmäßigen Intervallen und speichert Snapshots + Deltas

use crate::{bgp, db, models::{Baseline, Scope}};
use anyhow::Result;
use sqlx::sqlite::SqlitePool;
use std::time::Duration;
use tracing::{info, warn};

pub struct CollectorConfig {
    pub scope:       Scope,
    pub interval:    Duration,
    pub db_pool:     SqlitePool,
    pub baseline_id: i64,
}

pub async fn run(cfg: CollectorConfig) -> Result<()> {
    loop {
        info!("Collector: Snapshot wird abgerufen...");
        match bgp::fetch_prefixes(&cfg.scope).await {
            Ok(current) => {
                info!("Collector: {} Präfixe erhalten", current.len());
                // Baseline laden und Delta berechnen
                // (vereinfacht: in der echten Impl aus DB laden)
                let snapshot_id = chrono::Utc::now().timestamp();
                let delta = bgp::compute_delta(&[], &current, cfg.baseline_id);
                if let Err(e) = db::save_delta(&cfg.db_pool, &delta, snapshot_id).await {
                    warn!("DB-Fehler beim Speichern des Deltas: {}", e);
                }
            }
            Err(e) => warn!("Collector: BGP-Abruf fehlgeschlagen: {}", e),
        }
        tokio::time::sleep(cfg.interval).await;
    }
}

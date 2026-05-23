//! SQLite-Persistenzschicht für Baselines, Snapshots und Deltas

use crate::models::{Baseline, Delta};
use anyhow::Result;
use sqlx::{sqlite::SqlitePool, Row};

pub async fn init(pool: &SqlitePool) -> Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS baselines (
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            label   TEXT NOT NULL,
            scope   TEXT NOT NULL,    -- JSON
            created TEXT NOT NULL,
            data    TEXT NOT NULL     -- JSON blob (Prefix-Array)
        );
        CREATE TABLE IF NOT EXISTS snapshots (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            baseline_id INTEGER NOT NULL,
            taken_at    TEXT NOT NULL,
            data        TEXT NOT NULL  -- JSON blob
        );
        CREATE TABLE IF NOT EXISTS deltas (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            baseline_id INTEGER NOT NULL,
            snapshot_id INTEGER NOT NULL,
            computed_at TEXT NOT NULL,
            data        TEXT NOT NULL  -- JSON blob
        );
        "#,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn save_baseline(pool: &SqlitePool, baseline: &Baseline) -> Result<i64> {
    let scope_json = serde_json::to_string(&baseline.scope)?;
    let data_json = serde_json::to_string(&baseline.prefixes)?;
    let created_str = baseline.created.to_rfc3339();

    let row =
        sqlx::query("INSERT INTO baselines (label, scope, created, data) VALUES (?, ?, ?, ?)")
            .bind(&baseline.label)
            .bind(&scope_json)
            .bind(&created_str)
            .bind(&data_json)
            .execute(pool)
            .await?;

    Ok(row.last_insert_rowid())
}

pub async fn list_baselines(pool: &SqlitePool) -> Result<Vec<(i64, String, String)>> {
    let rows = sqlx::query("SELECT id, label, created FROM baselines ORDER BY created DESC")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
        .collect())
}

pub async fn save_delta(pool: &SqlitePool, delta: &Delta, snapshot_id: i64) -> Result<i64> {
    let data_json = serde_json::to_string(delta)?;
    let computed_str = delta.snapshot_time.to_rfc3339();
    let row = sqlx::query(
        "INSERT INTO deltas (baseline_id, snapshot_id, computed_at, data) VALUES (?, ?, ?, ?)",
    )
    .bind(delta.baseline_id)
    .bind(snapshot_id)
    .bind(&computed_str)
    .bind(&data_json)
    .execute(pool)
    .await?;
    Ok(row.last_insert_rowid())
}

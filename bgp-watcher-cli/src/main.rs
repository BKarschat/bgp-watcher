//! bgpw – BGP Watcher CLI
//!
//! Beispielaufrufe:
//!   bgpw baseline create --country IR --label "iran-baseline"
//!   bgpw baseline list
//!   bgpw snapshot --baseline-id 1
//!   bgpw delta --baseline-id 1
//!   bgpw watch --baseline-id 1 --interval 300

use anyhow::Result;
use bgp_watcher_core::config::{load_config, AppConfig};
use bgp_watcher_core::{
    bgp, db,
    models::{Baseline, Scope},
};
use chrono::Utc;
use clap::{Parser, Subcommand};
use core::option::Option;
use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::{fs, path::Path, str::FromStr};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "bgpw",
    about = "BGP Prefix Watcher – Monitoring & Delta-Analyse"
)]
struct Cli {
    /// Pfad zur SQLite-Datenbank
    #[arg(long, default_value = "bgpwatcher.db")]
    db: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Baseline-Verwaltung
    Baseline {
        #[command(subcommand)]
        action: BaselineAction,
    },
    /// Aktuellen Snapshot abrufen und mit Baseline vergleichen
    Delta {
        #[arg(long)]
        baseline_id: i64,
        #[arg(long)]
        json: bool,
    },
    /// Kontinuierliches Monitoring starten
    Watch {
        #[arg(long)]
        baseline_id: i64,
        #[arg(long, default_value = "300")]
        interval: u64,
    },
}

#[derive(Subcommand)]
enum BaselineAction {
    Create {
        #[arg(long)]
        country: Option<String>,
        #[arg(long)]
        asn: Option<u32>,
        #[arg(long)]
        label: String,
    },
    List,
    Show {
        id: i64,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = load_config();

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    let pool = bgp_watcher_core::db::create_pool(&config.database.path).await?;

    match cli.command {
        Commands::Baseline { action } => match action {
            BaselineAction::Create {
                country,
                asn,
                label,
            } => {
                let scope = if let Some(cc) = country {
                    Scope::Country(cc)
                } else if let Some(a) = asn {
                    Scope::Asn(a)
                } else {
                    anyhow::bail!("--country oder --asn angeben");
                };

                println!("Rufe Präfixe ab...");
                let prefixes = bgp::fetch_prefixes(&scope).await?;
                println!("  {} Präfixe gefunden", prefixes.len());

                let mut baseline = Baseline {
                    id: None,
                    label: label.clone(),
                    scope,
                    created: Utc::now(),
                    prefixes,
                };
                let id = db::save_baseline(&pool, &baseline).await?;
                baseline.id = Some(id);
                println!("✓ Baseline '{}' gespeichert (ID: {})", label, id);
            }
            BaselineAction::List => {
                let rows = db::list_baselines(&pool).await?;
                if rows.is_empty() {
                    println!("Keine Baselines vorhanden.");
                } else {
                    println!("{:<6} {:<30} {} {}", "ID", "Label", "Erstellt", "scope");
                    println!("{}", "-".repeat(70));
                    for (id, label, created, scope) in rows {
                        println!("{:<6} {:<30} {} {}", id, label, created, scope);
                    }
                }
            }
            BaselineAction::Show { id } => {
                println!("Baseline ID {} (Details folgen in v0.2)", id);
            }
        },

        Commands::Delta { baseline_id, json } => {
            println!(
                "Lade aktuelle Präfixe und vergleiche mit Baseline {}...",
                baseline_id
            );
            // Scope aus DB laden (vereinfacht hier als Country IR)
            let scope = Scope::Country("IR".to_string());
            let current = bgp::fetch_prefixes(&scope).await?;
            let delta = bgp::compute_delta(&[], &current, baseline_id);

            if json {
                println!("{}", serde_json::to_string_pretty(&delta)?);
            } else {
                println!("\n=== Delta zu Baseline {} ===", baseline_id);
                println!(
                    "  Snapshot:          {}",
                    delta.snapshot_time.format("%Y-%m-%d %H:%M UTC")
                );
                println!("  Baseline-Präfixe:  {}", delta.stats.total_baseline);
                println!("  Aktuell:           {}", delta.stats.total_current);
                println!("  ✚ Neu announced:   {}", delta.stats.added_count);
                println!("  ✖ Verschwunden:    {}", delta.stats.removed_count);
                println!("  ⚡ Origin geändert: {}", delta.stats.changed_count);
                println!("  Sichtbarkeit:      {:.1}%", delta.stats.visibility_pct);
            }
        }

        Commands::Watch {
            baseline_id,
            interval,
        } => {
            use bgp_watcher_core::collector::{run, CollectorConfig};
            use std::time::Duration;
            println!(
                "Starte Watcher für Baseline {} (Intervall: {}s)",
                baseline_id, interval
            );
            let cfg = CollectorConfig {
                scope: Scope::Country("IR".to_string()),
                interval: Duration::from_secs(interval),
                db_pool: pool,
                baseline_id,
            };
            run(cfg).await?;
        }
    }
    Ok(())
}

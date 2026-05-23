//! BGP-Datenerfassung über öffentliche APIs:
//!   - RIPE RIS (https://stat.ripe.net/data/)
//!   - RouteViews (via BGPStream oder CAIDA MRT-Dumps)
//!   - bgpview.io REST-API als einfacher Einstieg

use crate::models::{Prefix, RpkiStatus, Scope};
use anyhow::Result;
use ipnetwork::IpNetwork;
use serde::Deserialize;
use std::str::FromStr;

/// Abfrage aller announced Präfixe eines Landes oder ASN über RIPE RIS
pub async fn fetch_prefixes(scope: &Scope) -> Result<Vec<Prefix>> {
    match scope {
        Scope::Country(cc) => fetch_by_country(cc).await,
        Scope::Asn(asn) => fetch_by_asn(*asn).await,
        Scope::Prefix(pfx) => fetch_by_prefix(pfx).await,
    }
}

async fn fetch_by_asn(asn: u32) -> Result<Vec<Prefix>> {
    let url = format!(
        "https://stat.ripe.net/data/announced-prefixes/data.json?resource=AS{}",
        asn
    );
    let resp: RipeAnnouncedPrefixesResp = reqwest::get(&url).await?.json().await?;
    let prefixes = resp
        .data
        .prefixes
        .into_iter()
        .filter_map(|p| {
            let net = IpNetwork::from_str(&p.prefix).ok()?;
            Some(Prefix {
                prefix: net,
                origin_as: asn,
                as_path: vec![asn],
                observed: chrono::Utc::now(),
                country: None,
                rpki_status: RpkiStatus::Unknown,
            })
        })
        .collect();
    Ok(prefixes)
}

async fn fetch_by_country(cc: &str) -> Result<Vec<Prefix>> {
    // RIPE NCC-Ressourcen nach Land abfragen, dann Prefixe abrufen
    let url = format!(
        "https://stat.ripe.net/data/country-resource-list/data.json?resource={}",
        cc
    );
    let resp: serde_json::Value = reqwest::get(&url).await?.json().await?;
    let mut all = Vec::new();

    if let Some(asns) = resp["data"]["resources"]["asn"].as_array() {
        for asn_val in asns.iter().take(20) {
            // ersten 20 ASNs als Demo
            if let Some(asn_str) = asn_val.as_str() {
                if let Ok(asn) = asn_str.trim_start_matches("AS").parse::<u32>() {
                    if let Ok(mut pfxs) = fetch_by_asn(asn).await {
                        for p in &mut pfxs {
                            p.country = Some(cc.to_string());
                        }
                        all.extend(pfxs);
                    }
                }
            }
        }
    }
    Ok(all)
}

async fn fetch_by_prefix(pfx: &IpNetwork) -> Result<Vec<Prefix>> {
    let url = format!(
        "https://stat.ripe.net/data/prefix-overview/data.json?resource={}",
        pfx
    );
    let resp: serde_json::Value = reqwest::get(&url).await?.json().await?;
    let origin_as = resp["data"]["asns"][0]["asn"].as_u64().unwrap_or(0) as u32;
    Ok(vec![Prefix {
        prefix: *pfx,
        origin_as,
        as_path: vec![origin_as],
        observed: chrono::Utc::now(),
        country: None,
        rpki_status: RpkiStatus::Unknown,
    }])
}

/// Berechne Delta zwischen Baseline und aktueller Snapshot-Liste
pub fn compute_delta(
    baseline: &[Prefix],
    current: &[Prefix],
    baseline_id: i64,
) -> crate::models::Delta {
    use crate::models::{ChangeType, Delta, DeltaStats, PrefixChange};
    use std::collections::HashMap;

    let baseline_map: HashMap<String, &Prefix> =
        baseline.iter().map(|p| (p.prefix.to_string(), p)).collect();
    let current_map: HashMap<String, &Prefix> =
        current.iter().map(|p| (p.prefix.to_string(), p)).collect();

    let added: Vec<Prefix> = current
        .iter()
        .filter(|p| !baseline_map.contains_key(&p.prefix.to_string()))
        .cloned()
        .collect();

    let removed: Vec<Prefix> = baseline
        .iter()
        .filter(|p| !current_map.contains_key(&p.prefix.to_string()))
        .cloned()
        .collect();

    let mut changed = Vec::new();
    for cp in current.iter() {
        if let Some(bp) = baseline_map.get(&cp.prefix.to_string()) {
            if bp.origin_as != cp.origin_as {
                changed.push(PrefixChange {
                    prefix: cp.prefix,
                    before: (*bp).clone(),
                    after: cp.clone(),
                    change_type: ChangeType::OriginChanged,
                });
            }
        }
    }

    let visibility_pct = if baseline.is_empty() {
        100.0
    } else {
        (current.len() as f64 / baseline.len() as f64) * 100.0
    };

    let added_count = added.len();
    let removed_count = removed.len();
    let changed_count = changed.len();

    Delta {
        baseline_id,
        snapshot_time: chrono::Utc::now(),
        added,
        removed,
        changed,
        stats: DeltaStats {
            total_baseline: baseline.len(),
            total_current: current.len(),
            added_count: added_count,
            removed_count: removed_count,
            changed_count: changed_count,
            visibility_pct,
        },
    }
}

// ---- RIPE API Deserialisierungs-Typen ----

#[derive(Deserialize)]
struct RipeAnnouncedPrefixesResp {
    data: RipeAnnouncedPrefixesData,
}
#[derive(Deserialize)]
struct RipeAnnouncedPrefixesData {
    prefixes: Vec<RipePrefixEntry>,
}
#[derive(Deserialize)]
struct RipePrefixEntry {
    prefix: String,
}

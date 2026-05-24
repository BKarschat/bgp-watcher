use chrono::{DateTime, Utc};
use core::fmt;
use ipnetwork::IpNetwork;
use serde::{Deserialize, Serialize};
use std::fmt as other_fmt;

/// Ein beobachtetes BGP-Präfix mit Metadaten
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefix {
    pub prefix: IpNetwork,
    pub origin_as: u32,
    pub as_path: Vec<u32>,
    pub observed: DateTime<Utc>,
    pub country: Option<String>,
    pub rpki_status: RpkiStatus,
}

/// RPKI-Validierungsstatus eines Präfixes
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RpkiStatus {
    Valid,
    Invalid,
    NotFound,
    Unknown,
}

/// Baseline-Snapshot: Menge aller zu einem Zeitpunkt sichtbaren Präfixe eines AS/Landes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub id: Option<i64>,
    pub label: String, // z.B. "IR-2024-01-01"
    pub scope: Scope,
    pub created: DateTime<Utc>,
    pub prefixes: Vec<Prefix>,
}

/// Gültigkeitsbereich einer Abfrage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Scope {
    Country(String), // ISO-3166 z.B. "IR"
    Asn(u32),
    Prefix(IpNetwork),
}

/// Delta zwischen einer Baseline und aktuellem Stand
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delta {
    pub baseline_id: i64,
    pub snapshot_time: DateTime<Utc>,
    pub added: Vec<Prefix>,   // neu announced
    pub removed: Vec<Prefix>, // nicht mehr sichtbar
    pub changed: Vec<PrefixChange>,
    pub stats: DeltaStats,
}

/// Änderung an einem einzelnen Präfix
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefixChange {
    pub prefix: IpNetwork,
    pub before: Prefix,
    pub after: Prefix,
    pub change_type: ChangeType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChangeType {
    OriginChanged,
    AsPathChanged,
    RpkiChanged,
}

/// Aggregierte Delta-Statistiken
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaStats {
    pub total_baseline: usize,
    pub total_current: usize,
    pub added_count: usize,
    pub removed_count: usize,
    pub changed_count: usize,
    pub visibility_pct: f64, // % der Baseline noch sichtbar
}

impl other_fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::Country(cc) => write!(f, "country:{}", cc),
            Scope::Asn(asn) => write!(f, "ASN:{}", asn),
            Scope::Prefix(pre) => write!(f, "Prefix:{}", pre),
        }
    }
}

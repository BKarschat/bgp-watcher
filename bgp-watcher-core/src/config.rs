use serde::Deserialize;
use std::fs;

// Set default values if the is none value given
//

pub const CONFIG_PATH: &str = "config/default.toml";

fn default_db_path() -> String {
    "bgpwatcher.db".into()
}
fn default_interval_secs() -> u64 {
    300
}
fn default_max_asns() -> usize {
    50
}
fn default_web_listen() -> String {
    "0.0.0.0:8080".into()
}
fn default_static_dir() -> String {
    "web/static".into()
}
fn default_baseline_id() -> i64 {
    1
}

// Structs
//
#[derive(Debug, Deserialize, Clone)]
pub struct CollectorSettings {
    #[serde(default = "default_interval_secs")]
    pub interval_secs: u64,
    #[serde(default = "default_max_asns")]
    pub max_asns_per_country: usize,
    #[serde(default)]
    pub baseline_id: i64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub collector: CollectorSettings,
    #[serde(default)]
    pub web: WebConfig,
    #[serde(default)]
    pub scopes: Vec<ScopeEntry>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_path")]
    pub path: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct WebConfig {
    #[serde(default = "default_web_listen")]
    pub listen: String,
    #[serde(default = "default_static_dir")]
    pub static_dir: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ScopeEntry {
    pub kind: String,
    pub value: String,
    pub label: Option<String>,
}

// ── Default-Implementierungen (nötig für #[serde(default)] auf Struct-Ebene) ─

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: default_db_path(),
        }
    }
}

impl Default for CollectorSettings {
    fn default() -> Self {
        Self {
            interval_secs: default_interval_secs(),
            max_asns_per_country: default_max_asns(),
            baseline_id: default_baseline_id(),
        }
    }
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            listen: default_web_listen(),
            static_dir: default_static_dir(),
        }
    }
}

// Loader
//

pub fn load_config() -> AppConfig {
    match fs::read_to_string(CONFIG_PATH) {
        Ok(content) => toml::from_str(&content).unwrap_or_else(|e| {
            eprintln!("Config error in '{}': {} -use defaults", CONFIG_PATH, e);
            AppConfig::default()
        }),
        Err(_) => {
            eprintln!("Config '{}' not found - using defaults", CONFIG_PATH);
            AppConfig::default()
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        toml::from_str("").expect("empty toml has to be functional")
    }
}

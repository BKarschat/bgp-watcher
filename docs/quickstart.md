# Quickstart

## Voraussetzungen

- Rust ≥ 1.75 (stable)
- SQLite3 (via sqlx embedded)

## Build

```bash
cargo build --release
```

## Erste Schritte

### 1. Baseline anlegen

```bash
# Alle öffentlich sichtbaren Präfixe des Iran als Baseline speichern
./target/release/bgpw baseline create --country IR --label "iran-2024"

# Oder für ein einzelnes AS
./target/release/bgpw baseline create --asn 12880 --label "irancell-as12880"
```

### 2. Delta prüfen

```bash
# Aktuellen Stand mit Baseline vergleichen
./target/release/bgpw delta --baseline-id 1

# Als JSON ausgeben
./target/release/bgpw delta --baseline-id 1 --json | jq .stats
```

### 3. Kontinuierliches Monitoring

```bash
# Alle 5 Minuten neuen Snapshot, Delta gegen Baseline 1
./target/release/bgpw watch --baseline-id 1 --interval 300
```

### 4. Web-Frontend starten

```bash
# Daemon + Web-Server
BGPW_BASELINE_ID=1 BGPW_COUNTRY=IR ./target/release/bgpwd &
./target/release/bgpw-web
# → http://localhost:8080
```

## Umgebungsvariablen

| Variable           | Standard        | Beschreibung           |
|--------------------|-----------------|------------------------|
| `BGPW_DB`          | bgpwatcher.db   | SQLite-Datenbankpfad   |
| `BGPW_BASELINE_ID` | 1               | Baseline für Daemon    |
| `BGPW_COUNTRY`     | IR              | Land-Code (ISO-3166)   |
| `BGPW_INTERVAL`    | 300             | Sampling-Intervall (s) |
| `RUST_LOG`         | info            | Tracing-Level          |

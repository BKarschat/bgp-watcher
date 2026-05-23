# 🛰️ BGP Watcher

BGP-Präfix-Monitoring und Delta-Analyse in Rust.  
Überwacht öffentlich angekündigte IP-Präfixe für ein Land oder ASN via RIPE RIS,  
vergleicht sie gegen eine Baseline und macht Routing-Anomalien sichtbar.

## Features

- **Baseline erstellen** – Snapshot aller announced Präfixe für ein Land oder ASN
- **Delta-Analyse** – Neu announced, verschwunden, Origin-Wechsel
- **Sichtbarkeits-Score** – Wie viel % der Baseline ist noch sichtbar?
- **CLI** (`bgpw`) – für Scripting, Cron, CI
- **Daemon** (`bgpwd`) – automatisches Sampling im Hintergrund
- **Web-Frontend** – Dashboard mit Live-Updates via WebSocket
- **SQLite** – alles lokal, kein externer Dienst nötig

## Quickstart

```bash
cargo build --release

# Baseline für Iran anlegen
./target/release/bgpw baseline create --country IR --label "iran-baseline"

# Delta prüfen
./target/release/bgpw delta --baseline-id 1

# Web-Dashboard starten
./target/release/bgpw-web
# → http://localhost:8080
```

Vollständige Dokumentation: [docs/quickstart.md](docs/quickstart.md)

## Architektur

```
bgp-watcher-core   ←  bgpw (CLI)
                   ←  bgpwd (Daemon)
                   ←  bgpw-web (Axum REST + WS + SPA)
```

Details: [docs/architecture.md](docs/architecture.md)

## Datenquellen

- **RIPE NCC Stat API** – `stat.ripe.net/data/` (öffentlich, kein API-Key)
- Erweiterbar: BGPStream, RouteViews MRT-Dumps, RPKI (Routinator)

## License

MIT

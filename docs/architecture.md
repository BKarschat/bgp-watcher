# Architektur – BGP Watcher

## Übersicht

```
┌─────────────────────────────────────────────────────────┐
│                     bgp-watcher                          │
│                                                          │
│  ┌──────────────┐   ┌──────────────┐  ┌──────────────┐  │
│  │  bgpw (CLI)  │   │  bgpwd       │  │  bgpw-web    │  │
│  │              │   │  (Daemon)    │  │  (REST+WS)   │  │
│  └──────┬───────┘   └──────┬───────┘  └──────┬───────┘  │
│         │                  │                  │          │
│         └──────────────────▼──────────────────┘          │
│                    bgp-watcher-core                       │
│         ┌──────────┬───────────┬──────────────┐          │
│         │  models  │  bgp      │  db          │          │
│         │          │  (RIPE)   │  (SQLite)    │          │
│         └──────────┴───────────┴──────────────┘          │
└─────────────────────────────────────────────────────────┘
                              │
                    ┌─────────▼─────────┐
                    │ RIPE RIS / Stat   │
                    │ stat.ripe.net     │
                    └───────────────────┘
```

## Komponenten

| Crate              | Beschreibung                                      |
|--------------------|---------------------------------------------------|
| `bgp-watcher-core` | Shared Library: Modelle, BGP-Abruf, DB, Delta     |
| `bgp-watcher-cli`  | CLI-Tool `bgpw`: Baselines, Snapshots, Delta       |
| `bgp-watcher-daemon` | Hintergrunddienst `bgpwd`: automatische Sammlung |
| `bgp-watcher-web`  | Axum-Server: REST-API + WebSocket + SPA           |

## Datenfluss

1. **Baseline erstellen**: CLI/API ruft RIPE Stat ab → Präfixliste → SQLite
2. **Snapshot**: Collector fragt RIPE Stat ab → aktueller Zustand
3. **Delta**: Vergleich Baseline ↔ Snapshot → added / removed / changed
4. **Frontend**: REST-API liefert Delta-JSON → Chart.js + Tabellen

## Erweiterungspunkte

- BGPStream-Integration für historische MRT-Dumps
- RPKI-Validierung via Routinator/OctoRPKI
- Alerting via Webhook / E-Mail
- Multi-Scope-Dashboards (mehrere Länder gleichzeitig)

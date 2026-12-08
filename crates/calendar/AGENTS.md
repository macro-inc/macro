# crates/calendar

Calendar: events, sync and sharing (`calendar_events`), scheduling links (`calendar_scheduling`), and the cal.com booking webhooks (`calcom_webhooks`).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`calcom_webhooks`](calcom_webhooks/AGENTS.md), [`calendar_events`](calendar_events/AGENTS.md), [`calendar_scheduling`](calendar_scheduling/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

# crates

Reusable backend libraries, domain crates and adapters, grouped one level deep
by feature. A group's `AGENTS.md` lists its crates. Layering rules between
groups live in [`.config/layers.toml`](../.config/layers.toml) and are checked
by `cargo x deps`; see [Rust development](../docs/development/rust.md#crate-layers).

Groups: [`accounts/`](accounts/AGENTS.md), [`ai/`](ai/AGENTS.md), [`aws/`](aws/AGENTS.md), [`billing/`](billing/AGENTS.md), [`calendar/`](calendar/AGENTS.md), [`clients/`](clients/AGENTS.md), [`comms/`](comms/AGENTS.md), [`databases/`](databases/AGENTS.md), [`documents/`](documents/AGENTS.md), [`email/`](email/AGENTS.md), [`engines/`](engines/AGENTS.md), [`entities/`](entities/AGENTS.md), [`graphql/`](graphql/AGENTS.md), [`importers/`](importers/AGENTS.md), [`integrations/`](integrations/AGENTS.md), [`local_cache/`](local_cache/AGENTS.md), [`macro_db/`](macro_db/AGENTS.md), [`notifications/`](notifications/AGENTS.md), [`passwords/`](passwords/AGENTS.md), [`platform/`](platform/AGENTS.md), [`projects/`](projects/AGENTS.md), [`search/`](search/AGENTS.md), [`service_urls/`](service_urls/AGENTS.md), [`testing/`](testing/AGENTS.md), [`types/`](types/AGENTS.md), [`whatsapp/`](whatsapp/AGENTS.md).

Each group's `AGENTS.md` lists its crates; the full table with one line per group is in [README.md](README.md).

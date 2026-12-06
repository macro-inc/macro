# crates/types

Leaf value types shared across the backend and the web client: ids (`macro_user_id`, `bot_id`, `harness_id`), tokens, entity kinds, owners and error responses, and the `shared_types`/`<area>_types` wire models. No I/O; `sqlx`, `utoipa` and similar derives sit behind optional features. New ids get their own `ids/<thing>_id` crate.

Layer: `types` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Subgroups: [`ids`](ids/AGENTS.md) (typed ids), [`primitives`](primitives/AGENTS.md)
(small shared helpers and value types) and [`models`](models/AGENTS.md) (wire
models); each lists its crates.

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

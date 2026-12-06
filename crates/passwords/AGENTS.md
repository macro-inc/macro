# crates/passwords

Passwords: the password vault (`passwords`, backed by OpenBao), its events and
realtime fan-out, and password import from other managers, with its wasm build
for the web app.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`password_events`](password_events/AGENTS.md), [`password_import`](import/password_import/AGENTS.md), [`password_import/fuzz`](import/password_import/fuzz/AGENTS.md), [`password_import_wasm`](import/password_import_wasm/AGENTS.md), [`password_realtime`](password_realtime/AGENTS.md), [`passwords`](passwords/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate, and this group's notes, are in [README.md](README.md).

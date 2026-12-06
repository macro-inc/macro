# crates/passwords

## What it is

Passwords: the password vault (`passwords`, backed by OpenBao), its events and
realtime fan-out, and password import from other managers, with its wasm build
for the web app.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`password_events`](password_events/AGENTS.md) | Kafka event models for the `macro.passwords` topic: committed vault facts addressed to one account, such as the resolution of an agent's access request. |
| [`password_import`](import/password_import/AGENTS.md) | Passwords import: parses 1Password and Bitwarden exports into items the team vault (`crates/passwords/passwords`) accepts. |
| [`password_import/fuzz`](import/password_import/fuzz/AGENTS.md) |  |
| [`password_import_wasm`](import/password_import_wasm/AGENTS.md) | The browser adapter for `password_import`: wasm-bindgen `detect` and `parse`, returning the parsed export in the vault's import batch shapes. |
| [`password_realtime`](password_realtime/AGENTS.md) | Live fan-out of `macro.password_vault` hints to this process's GraphQL subscribers, keyed by vault. |
| [`password_realtime/core`](password_realtime/core/AGENTS.md) (package `password_realtime_core`) | Part of `password_realtime`: the domain: models, ports and services. No I/O. |
| [`password_realtime/inbound`](password_realtime/inbound/AGENTS.md) (package `password_realtime_inbound`) | Part of `password_realtime`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`passwords`](passwords/AGENTS.md) | Team credential vault hosted by document_storage_service. |
| [`passwords/core`](passwords/core/AGENTS.md) (package `passwords_core`) | Part of `passwords`: the domain: models, ports and services. No I/O. |
| [`passwords/inbound`](passwords/inbound/AGENTS.md) (package `passwords_inbound`) | Part of `passwords`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`passwords/outbound`](passwords/outbound/AGENTS.md) (package `passwords_outbound`) | Part of `passwords`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/passwords/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

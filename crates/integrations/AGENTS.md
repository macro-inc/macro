# crates/integrations

Integrations with outside tools: GitHub (the app, pull requests, patches), connectors, inbound webhooks and their signatures, Granola sync, and link unfurling. Importers from other tools are `crates/importers`.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`connector_client`](connector_client/AGENTS.md), [`integration_catalog`](integration_catalog/AGENTS.md), [`integrations`](integrations/AGENTS.md), the sources ([`source_composio`](sources/source_composio/AGENTS.md), [`source_custom`](sources/source_custom/AGENTS.md), [`source_macro_connect`](sources/source_macro_connect/AGENTS.md), [`source_nango`](sources/source_nango/AGENTS.md), [`source_native`](sources/source_native/AGENTS.md), [`source_pipedream`](sources/source_pipedream/AGENTS.md)), [`git_patch`](git_patch/AGENTS.md), [`github`](github/AGENTS.md), [`github_pull_requests`](github_pull_requests/AGENTS.md), [`granola_sync`](granola_sync/AGENTS.md), [`unfurl`](unfurl/AGENTS.md), [`webhook`](webhook/AGENTS.md), [`webhook_signature`](webhook_signature/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

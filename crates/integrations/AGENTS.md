# crates/integrations

Integrations with outside tools: GitHub (the app, pull requests, patches), inbound webhooks and their signatures, the Notion, Linear and Jira importers with their tracker, Granola sync, and link unfurling.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`connectors`](connectors/AGENTS.md), [`git_patch`](git_patch/AGENTS.md), [`github`](github/AGENTS.md), [`github_pull_requests`](github_pull_requests/AGENTS.md), [`granola_sync`](granola_sync/AGENTS.md), [`import`](import/AGENTS.md), [`import_attio`](import_attio/AGENTS.md), [`import_drive`](import_drive/AGENTS.md), [`import_hubspot`](import_hubspot/AGENTS.md), [`import_jira`](import_jira/AGENTS.md), [`import_linear`](import_linear/AGENTS.md), [`import_notion`](import_notion/AGENTS.md), [`import_tracker`](import_tracker/AGENTS.md), [`unfurl`](unfurl/AGENTS.md), [`webhook`](webhook/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

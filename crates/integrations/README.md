# crates/integrations

## What it is

Integrations with outside tools: GitHub (the app, pull requests, patches), connectors, inbound webhooks and their signatures, Granola sync, and link unfurling. Importers from other tools are `crates/importers`.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`connector_client`](connector_client/AGENTS.md) | Macro's OAuth client for the connector service (Macro Connect): discovery, PAR, PKCE, DPoP, `private_key_jwt`, Grant Management, the proxy and SET verification. |
| [`integration_catalog`](integration_catalog/AGENTS.md) | The connector catalog's composition: builds the `integrations` services over every source, keeps the catalog tables in Postgres, and has the services' fake. The only crate that names a source. |
| [`integrations`](integrations/AGENTS.md) | Owns connected apps and MCP servers, connection policy and the shared API/MCP services. |
| [`integrations/core`](integrations/core/AGENTS.md) (package `integrations_core`) | Part of `integrations`: the domain: models, ports and services. No I/O. |
| [`integrations/inbound`](integrations/inbound/AGENTS.md) (package `integrations_inbound`) | Part of `integrations`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`integrations/outbound`](integrations/outbound/AGENTS.md) (package `integrations_outbound`) | Part of `integrations`: the outbound plumbing the sources share (`mcp_servers`, guarded HTTP, audit), for the sources and `integration_catalog` only. |
| [`sources/source_composio`](sources/source_composio/AGENTS.md) | Composio as a source of connections. |
| [`sources/source_custom`](sources/source_custom/AGENTS.md) | Servers users add by URL, as a source of connections. |
| [`sources/source_macro_connect`](sources/source_macro_connect/AGENTS.md) | The connector service (Macro Connect) as a source of connections. |
| [`sources/source_nango`](sources/source_nango/AGENTS.md) | Nango Cloud as a source of connections. |
| [`sources/source_native`](sources/source_native/AGENTS.md) | Macro's own integrations (the GitHub account link and the built-in vendor MCP servers) as a source of connections. |
| [`sources/source_pipedream`](sources/source_pipedream/AGENTS.md) | Pipedream as a source of connections: its stored rows, listed and never called. |
| [`git_patch`](git_patch/AGENTS.md) | Shared infrastructure for the agent sessions and GitHub integration features: parses git-style unified diffs into per-file facts, cuts them to a size budget, and builds … |
| [`github`](github/AGENTS.md) | Backs the GitHub integration used by agent sessions and document storage: GitHub account linking, the GitHub App install/webhook sync, and the OAuth link flow, following … |
| [`github/core`](github/core/AGENTS.md) (package `github_core`) | Part of `github`: the domain: models, ports and services. No I/O. |
| [`github/inbound`](github/inbound/AGENTS.md) (package `github_inbound`) | Part of `github`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`github/outbound`](github/outbound/AGENTS.md) (package `github_outbound`) | Part of `github`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`github_pull_requests`](github_pull_requests/AGENTS.md) | Backs the GitHub integration's pull request surface (agent session changesets and PR review): the PR model, stored as `foreign_entity` records, the rules for merging … |
| [`github_pull_requests/core`](github_pull_requests/core/AGENTS.md) (package `github_pull_requests_core`) | Part of `github_pull_requests`: the domain: models, ports and services. No I/O. |
| [`github_pull_requests/inbound`](github_pull_requests/inbound/AGENTS.md) (package `github_pull_requests_inbound`) | Part of `github_pull_requests`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`github_pull_requests/outbound`](github_pull_requests/outbound/AGENTS.md) (package `github_pull_requests_outbound`) | Part of `github_pull_requests`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`granola_sync`](granola_sync/AGENTS.md) | Imports Granola meeting notes as private Macro calls. |
| [`granola_sync/core`](granola_sync/core/AGENTS.md) (package `granola_sync_core`) | Part of `granola_sync`: the domain: models, ports and services. No I/O. |
| [`granola_sync/inbound`](granola_sync/inbound/AGENTS.md) (package `granola_sync_inbound`) | Part of `granola_sync`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`granola_sync/outbound`](granola_sync/outbound/AGENTS.md) (package `granola_sync_outbound`) | Part of `granola_sync`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`unfurl`](unfurl/AGENTS.md) | Shared infrastructure for link previews, used by email and CRM — a hex crate for URL unfurling: fetches a URL's meta tags (title, description, image, favicon) with SSRF … |
| [`unfurl/core`](unfurl/core/AGENTS.md) (package `unfurl_core`) | Part of `unfurl`: the domain: models, ports and services. No I/O. |
| [`unfurl/inbound`](unfurl/inbound/AGENTS.md) (package `unfurl_inbound`) | Part of `unfurl`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`unfurl/outbound`](unfurl/outbound/AGENTS.md) (package `unfurl_outbound`) | Part of `unfurl`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`webhook`](webhook/AGENTS.md) | Part of the integrations feature — lets external systems subscribe to Macro events. |
| [`webhook/core`](webhook/core/AGENTS.md) (package `webhook_core`) | Part of `webhook`: the domain: models, ports and services. No I/O. |
| [`webhook/inbound`](webhook/inbound/AGENTS.md) (package `webhook_inbound`) | Part of `webhook`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`webhook/outbound`](webhook/outbound/AGENTS.md) (package `webhook_outbound`) | Part of `webhook`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`webhook_signature`](webhook_signature/AGENTS.md) |  |

## Recipes

- Add a crate here: create `crates/integrations/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

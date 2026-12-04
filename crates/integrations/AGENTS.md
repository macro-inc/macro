# crates/integrations

## What it is

Integrations with outside tools: GitHub (the app, pull requests, patches), inbound webhooks and their signatures, the Notion, Linear and Jira importers with their tracker, Granola sync, and link unfurling.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`connectors`](connectors/AGENTS.md) | Owns connected apps and MCP servers, connection policy and the shared API/MCP services. |
| [`connectors/core`](connectors/core/AGENTS.md) (package `connectors_core`) | Part of `connectors`: the domain: models, ports and services. No I/O. |
| [`connectors/inbound`](connectors/inbound/AGENTS.md) (package `connectors_inbound`) | Part of `connectors`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`connectors/outbound`](connectors/outbound/AGENTS.md) (package `connectors_outbound`) | Part of `connectors`: the outbound adapters behind the core's ports: storage, queues and external clients. |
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
| [`import`](import/AGENTS.md) | Belongs to AI chat and Settings: the import pipeline tracking external items (Linear and Jira issues, Notion pages, Slack channels) as they're discovered, accepted, and … |
| [`import/core`](import/core/AGENTS.md) (package `import_core`) | Part of `import`: the domain: models, ports and services. No I/O. |
| [`import/inbound`](import/inbound/AGENTS.md) (package `import_inbound`) | Part of `import`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`import/outbound`](import/outbound/AGENTS.md) (package `import_outbound`) | Part of `import`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_attio`](import_attio/AGENTS.md) | Read-only Attio CRM inventory for the workspace importer, plus a labelled stand-in workspace for tests. |
| [`import_attio/core`](import_attio/core/AGENTS.md) (package `import_attio_core`) | Part of `import_attio`: the domain: models, ports and services. No I/O. |
| [`import_attio/outbound`](import_attio/outbound/AGENTS.md) (package `import_attio_outbound`) | Part of `import_attio`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_drive`](import_drive/AGENTS.md) | Read-only Google Drive inventory and downloads for the reviewed workspace importer. |
| [`import_drive/core`](import_drive/core/AGENTS.md) (package `import_drive_core`) | Part of `import_drive`: the domain: models, ports and services. No I/O. |
| [`import_drive/outbound`](import_drive/outbound/AGENTS.md) (package `import_drive_outbound`) | Part of `import_drive`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_hubspot`](import_hubspot/AGENTS.md) | HubSpot import source and connection handling. |
| [`import_hubspot/core`](import_hubspot/core/AGENTS.md) (package `import_hubspot_core`) | Part of `import_hubspot`: the domain: models, ports and services. No I/O. |
| [`import_hubspot/outbound`](import_hubspot/outbound/AGENTS.md) (package `import_hubspot_outbound`) | Part of `import_hubspot`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_jira`](import_jira/AGENTS.md) | Read-only Jira Cloud workspace inventory. |
| [`import_linear`](import_linear/AGENTS.md) | Read-only Linear workspace inventory. |
| [`import_notion`](import_notion/AGENTS.md) | Part of the Notion import feature. |
| [`import_notion/core`](import_notion/core/AGENTS.md) (package `import_notion_core`) | Part of `import_notion`: the domain: models, ports and services. No I/O. |
| [`import_notion/outbound`](import_notion/outbound/AGENTS.md) (package `import_notion_outbound`) | Part of `import_notion`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_tracker`](import_tracker/AGENTS.md) | Shared read-only issue tracker contracts and Pipedream transport. |
| [`import_tracker/core`](import_tracker/core/AGENTS.md) (package `import_tracker_core`) | Part of `import_tracker`: the domain: models, ports and services. No I/O. |
| [`import_tracker/outbound`](import_tracker/outbound/AGENTS.md) (package `import_tracker_outbound`) | Part of `import_tracker`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`unfurl`](unfurl/AGENTS.md) | Shared infrastructure for link previews, used by email and CRM — a hex crate for URL unfurling: fetches a URL's meta tags (title, description, image, favicon) with SSRF … |
| [`unfurl/core`](unfurl/core/AGENTS.md) (package `unfurl_core`) | Part of `unfurl`: the domain: models, ports and services. No I/O. |
| [`unfurl/inbound`](unfurl/inbound/AGENTS.md) (package `unfurl_inbound`) | Part of `unfurl`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`unfurl/outbound`](unfurl/outbound/AGENTS.md) (package `unfurl_outbound`) | Part of `unfurl`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`webhook`](webhook/AGENTS.md) | Part of the integrations feature — lets external systems subscribe to Macro events. |
| [`webhook/core`](webhook/core/AGENTS.md) (package `webhook_core`) | Part of `webhook`: the domain: models, ports and services. No I/O. |
| [`webhook/inbound`](webhook/inbound/AGENTS.md) (package `webhook_inbound`) | Part of `webhook`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`webhook/outbound`](webhook/outbound/AGENTS.md) (package `webhook_outbound`) | Part of `webhook`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `webhook_signature` |  |

## Recipes

- Add a crate here: create `crates/integrations/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

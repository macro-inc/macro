# crates/importers

## What it is

Importers that bring work from other tools into Macro through the user's
connected apps (`crates/integrations/connectors`): the shared import pipeline (`import`), its provider
importers (Asana, Attio, ClickUp, Google Drive, HubSpot, Jira, Linear, Notion)
and the import tracker.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`import`](import/AGENTS.md) | Belongs to AI chat and Settings: the import pipeline tracking external items (Linear and Jira issues, Notion pages, Slack channels) as they're discovered, accepted, and … |
| [`import/core`](import/core/AGENTS.md) (package `import_core`) | Part of `import`: the domain: models, ports and services. No I/O. |
| [`import/inbound`](import/inbound/AGENTS.md) (package `import_inbound`) | Part of `import`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`import/outbound`](import/outbound/AGENTS.md) (package `import_outbound`) | Part of `import`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_asana`](import_asana/AGENTS.md) |  |
| [`import_attio`](import_attio/AGENTS.md) | Read-only Attio CRM inventory for the workspace importer, plus a labelled stand-in workspace for tests. |
| [`import_attio/core`](import_attio/core/AGENTS.md) (package `import_attio_core`) | Part of `import_attio`: the domain: models, ports and services. No I/O. |
| [`import_attio/outbound`](import_attio/outbound/AGENTS.md) (package `import_attio_outbound`) | Part of `import_attio`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`import_clickup`](import_clickup/AGENTS.md) |  |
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
| [`import_tracker`](import_tracker/AGENTS.md) | Shared read-only issue tracker contracts and the paced transport over a connection's API. |
| [`import_tracker/core`](import_tracker/core/AGENTS.md) (package `import_tracker_core`) | Part of `import_tracker`: the domain: models, ports and services. No I/O. |
| [`import_tracker/outbound`](import_tracker/outbound/AGENTS.md) (package `import_tracker_outbound`) | Part of `import_tracker`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Notes

- An importer reads an app's REST API only through a connection that counts
  with API access. Until the connector service lists REST definitions for
  Asana, Attio, ClickUp and HubSpot (it lists them as MCP only, or not at
  all), those imports answer "not available" (`ImportError::SourceUnavailable`,
  from `ApiConnectionsService::provides_api`), not "connect it". They turn on
  by themselves once a REST definition is listed.
- Slack import reads Slack's Web API (`conversations.list`,
  `conversations.members`, `users.list`) through the user's Slack connection;
  agent-led Notion import calls Notion's hosted MCP `notion-fetch` tool
  through the user's `notion-mcp` connection. Granola sync reads
  `public-api.granola.ai` through the `granola` REST connection
  (`crates/integrations/granola_sync`).

## Recipes

- Add a crate here: create `crates/importers/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

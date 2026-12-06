---
pr: 9500
title: "fix(pipedream_mcp): overlays hide Pipedream grants, not Connect's"
date: 2026-11-04
area: "pipedream_mcp"
crates:
  - "agent_harness"
  - "pipedream_mcp"
  - "src"
paths:
  - ".sqlx/query-2586dbc8ee1e6271c0479e672c84e69c394e70d7d8318f369a4803c0d3da20d5.json"
  - ".sqlx/query-5c770383b05fea77d04238a17ec1586574473163aff7d0a42855429f8982620e.json"
  - ".sqlx/query-d2f47c99f95dafb57b6796e2c08e586db8eee0f899581fb930d52a2479121681.json"
  - "crates/agent_harness/src/outbound/connected_apps.rs"
  - "crates/agent_harness/src/outbound/connected_apps/test.rs"
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/domain/service/discovery.rs"
  - "crates/pipedream_mcp/src/domain/service/discovery/test.rs"
  - "crates/pipedream_mcp/src/outbound/pg_connection_repo.rs"
  - "crates/pipedream_mcp/src/outbound/pg_connection_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(pipedream_mcp): overlays hide Pipedream grants, not Connect's

[#9500](https://github.com/macro-inc/macro/pull/9500), merged 2026-11-04.

## Symptom

Completing a Connect authorization could leave an overlaid app absent from the connections list and unavailable to agents.

## Root cause

`mcp_overlays` filtered connection rows in `list`, `load`, and `list_enabled_for_app` regardless of their provider.

## Fix

The connection repository preserves rows with provider `connect` for overlaid apps. `ConnectorDiscovery::connected` and `PipedreamConnectedApps` honor a Connect row before resolving the overlay's native connection.

## How it was found

Development authorization returned success, but the app was absent from `/connections` and its tools were unavailable.

## Prevention

`crates/pipedream_mcp/src/outbound/pg_connection_repo/test.rs`, `src/domain/service/discovery/test.rs`, and `crates/agent_harness/src/outbound/connected_apps/test.rs` cover provider precedence and visibility.

## Prior art

None found.

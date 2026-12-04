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
source: backfilled
---

# fix(pipedream_mcp): overlays hide Pipedream grants, not Connect's

[#9500](https://github.com/macro-inc/macro/pull/9500), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On Macro dev with the `macro-connect` flag, I connected GitHub: consent finished, `/pipedream/mcp/connect/complete` answered 200, and GitHub never appeared in `/connections`. The agent reported no GitHub tools. Linear, Slack, and Google Calendar connected fine on the same account.

`mcp_overlays` hides a connection row from `list`, `load`, and `list_enabled_for_app`, whichever provider owns it. Overlays exist to retire Pipedream grants, but they hide Connect's too. 20 of the 39 Connect apps in Macro's catalog are overlaid: apify, airtable_oauth, apollo_io_oauth, attio, calendly_v2, clickup, cloudflare_api_key, coda, github, klaviyo, monday, netlify, paypal, posthog, openphone, sentry, stripe, todoist, typeform, webflow. The router already drops these overlays for flagged users, so they get the Connect flow and then no connection.

- The three store reads now return `provider = 'connect'` rows for overlaid apps. Pipedream rows stay hidden.
- `ConnectorDiscovery::connected` and `PipedreamConnectedApps` read a Connect row before asking the overlay's native connection. A disabled Connect row counts as not connected, even when a native connection exists.
- The three `.sqlx` entries moved to their new query hashes. The columns are unchanged.

Only rows with `provider = 'connect'` behave differently, and only flagged users have those.

Tested: `cargo test -p pipedream_mcp` and the overlay and connected-apps tests in `agent_harness`, against Postgres with all migrations applied. New tests cover the store and both status checks. Not run on dev: that needs this merged and deployed, then I'll reconnect GitHub there and call a tool.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

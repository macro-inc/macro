---
pr: 9211
title: "fix(graphql): read agent session rows with the viewer's team"
date: 2026-11-02
area: "graphql"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/loaders.rs"
  - "docs/guides/add-graphql-field.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(graphql): read agent session rows with the viewer's team

[#9211](https://github.com/macro-inc/macro/pull/9211), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

PR status in agent sessions is often grey: the sidebar row's PR icon shows no state.

Macro tasks:
- MACRO-4331

Task: https://macro.com/app/task/01a1884f-1242-7a17-b6b0-b2cb9907a12d

The list query reads each session's linked PR with the viewer's team, because GitHub PR entities are stored for the team: on dev, every session's linked PR is team-stored and none are user-stored. The web client then refreshes a session's row through `agentSession` (`AgentSessionRow`) whenever the session reports a change: a turn starting or ending, a rename, an archive. DSS built that loader with `soup_item_loader`, which never looks up the viewer's team. Each refresh therefore came back with `pullRequestState: null` and replaced the list's known state in the normalized cache. Any session that had run since the list loaded turned grey.

## Fix

- `graphql_soup::AgentSessionEntityLoader` and `PrimarySoupItemLoader` get `::new` constructors that always recheck team access, and their fields are no longer public, so a loader without the viewer's team can't be wired in again.
- DSS (`server.rs`) builds both through the constructors. `PrimarySoupItemLoader` already had team access; the agent-session loader did not.
- `complete_graph` test: an `agentSession` read must reach Soup with the viewer's team receipt. It failed against the old wiring. The fake access service now grants the team receipt.
- Docs: `docs/guides/add-graphql-field.md` now says `soupUpdates` hydration reads the primary (it said replica) and documents the team-access rule. `crates/graphql_soup/AGENTS.md` adds the same gotcha.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(graphql): read agent session rows with the viewer's team

[#9211](https://github.com/macro-inc/macro/pull/9211), merged 2026-11-02.

## Symptom

An agent session's known pull request state could turn gray after a turn, rename, or archive refreshed the row.

## Root cause

The primary `agentSession` loader lacked viewer team context, so it returned a null status for the team's PR and overwrote the normalized row.

## Fix

Build the primary Soup and session loaders with access-aware team resolution. Session row refreshes can now read linked pull requests scoped to the viewer's team.

## How it was found

_not recorded_

## Prevention

`crates/complete_graph/src/schema/test.rs` adds `agent_session_read_carries_the_viewer_team_for_its_linked_pr`.

## Prior art

- [#7692](https://github.com/macro-inc/macro/pull/7692): It introduced the primary session loader whose team scope was missing.

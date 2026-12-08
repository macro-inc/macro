---
pr: 7692
title: "fix(agent-session): read a just-created session from the primary"
date: 2026-10-07
area: "agent-session"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(agent-session): read a just-created session from the primary

[#7692](https://github.com/macro-inc/macro/pull/7692), merged 2026-10-07.

## Symptom

A new agent session could fail with an access error. Reloading could open an empty session because the first prompt was never sent.

## Root cause

The GraphQL session log lookup read from the Soup replica before the newly written session was visible there.

## Fix

Wire a primary-backed `AgentSessionEntityLoader` into GraphQL for the specific session lookup. Continue using the existing list loader for list reads.

## How it was found

Production traces showed a successful REST load and a null GraphQL lookup for new sessions.

## Prevention

`crates/complete_graph/src/schema/test.rs` adds `agent_session_is_read_from_the_primary_not_the_list_replica`.

## Prior art

- [#7206](https://github.com/macro-inc/macro/pull/7206): It moved the client session log read to GraphQL.

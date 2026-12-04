---
pr: 11037
title: "fix(agent-sessions): match scoped paths under API versions and the GraphQL mount"
date: 2026-11-17
area: "agent-sessions"
crates:
  - "agent_correlation"
  - "document_storage_service"
paths:
  - "Cargo.lock"
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/Cargo.toml"
  - "crates/agent_correlation/src/scope.rs"
  - "crates/agent_correlation/src/scope/test.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/api/graphql_soup/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): match scoped paths under API versions and the GraphQL mount

[#11037](https://github.com/macro-inc/macro/pull/11037), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A scoped session's code holds a credential whose scope every service enforces by matching the request path against the scope's lists (`crates/agent_correlation/src/scope.rs`). The scoped sessions are runs that send nothing and suggestion generations. Two families of real paths matched nothing, so a run that sends nothing could make requests its scope refuses.

## Fix

- **API versions.** `matches()` accepts an optional `/v<digits>` segment after the optional service prefix. Document storage, cognition and notification serve every route under `/{version}` as well as unversioned, and `validate_api_version` answers unknown versions with 404.
- **Percent-decoded segments.** Path segments are compared percent-decoded, one at a time. Routers decode the parameters they match, so `/dss/%76%31/…` routes as `v1` and must match as a version; an encoded slash stays inside its segment.
- **GraphQL path.** `ANY_WRITE` names GraphQL and its WebSocket where document storage mounts them: `/items/soup/graphql` and `/items/soup/graphql/ws`.
- **GraphQL test bound to the mount.** Document storage's `no_scope_reaches_graphql_where_it_is_mounted` builds the paths from the router's own constants (`ITEMS_PATH`, `GRAPHQL_PATH`, `GRAPHQL_SUBSCRIPTION_PATH`). It checks them at the root and under `/dss`, with and without a version, so moving the mount fails the test until the scope follows.
- **Versioned refusal test.** A scope test refuses every `SENDS` entry under each service prefix and API version.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

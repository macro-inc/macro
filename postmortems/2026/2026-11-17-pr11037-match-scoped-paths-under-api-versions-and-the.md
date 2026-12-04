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
source: enriched
---

# fix(agent-sessions): match scoped paths under API versions and the GraphQL mount

[#11037](https://github.com/macro-inc/macro/pull/11037), merged 2026-11-17.

## Symptom

Scoped agent requests could reach restricted routes presented through a versioned API
path, and the mounted GraphQL path was missing from the write restriction.

## Root cause

 `crates/agent_correlation/src/scope.rs` matched paths without normalizing the service
API version and segment encoding. Its GraphQL rule omitted the actual `items` mount.

## Fix

`scope.rs` matches decoded path segments and handles an optional API version after the
service prefix. The GraphQL rules use the document-storage router's mounted paths for
HTTP and subscriptions.

## How it was found

_not recorded_

## Prevention

`crates/agent_correlation/src/scope/test.rs` covers the versioned and encoded forms.
`services/document_storage_service/src/api/graphql_soup/test.rs` derives its tests from
router constants and checks the restrictions at the mount.

## Prior art

None found.

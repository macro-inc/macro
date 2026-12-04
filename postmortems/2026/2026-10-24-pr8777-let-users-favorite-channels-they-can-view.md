---
pr: 8777
title: "fix(favorites): let users favorite channels they can view"
date: 2026-10-24
area: "favorites"
crates:
  - "document_storage_service"
  - "favorites"
paths:
  - "crates/favorites/AGENTS.md"
  - "crates/favorites/src/domain/mutation_service/test.rs"
  - "crates/favorites/src/domain/ports.rs"
  - "crates/favorites/src/domain/service.rs"
  - "crates/favorites/src/domain/service/test.rs"
  - "crates/favorites/src/inbound/axum_router.rs"
  - "crates/favorites/src/inbound/axum_router/test.rs"
  - "services/document_storage_service/src/api/documents/initialize_starter_docs.rs"
severity: user-facing
source: enriched
---

# fix(favorites): let users favorite channels they can view

[#8777](https://github.com/macro-inc/macro/pull/8777), merged 2026-10-24.

## Symptom

Favoriting a channel failed with an authorization error and the UI showed Failed to update favorites.

## Root cause

The favorites authorizer requested a `ViewAccessLevel` receipt, which rejected channel-role permissions returned by `get_entity_permission`.

## Fix

`favorites/src/domain/ports.rs` introduces `FavoriteView`, which accepts ordinary View access or the channel view requirement. The mutation, REST route, and starter-doc path use the same receipt type.

## How it was found

Failed channel favorite spans lined up with recorded clicks on the Favorite control.

## Prevention

`favorites/src/domain/mutation_service/test.rs` checks the channel case through the blanket authorizer.

## Prior art

- [#6215](https://github.com/macro-inc/macro/pull/6215): Shipped the GraphQL favorite path that required `ViewAccessLevel`.
- [#8361](https://github.com/macro-inc/macro/pull/8361): Switched the REST extractor to the permission lookup that returns channel roles.

---
pr: 4541
title: "fix(favorites): use preview for favorites name resolution"
date: 2026-07-07
area: "favorites"
crates: []
paths:
  - "js/app/packages/app/component/FavoriteIcon.tsx"
  - "js/app/packages/app/component/ItemDragAndDrop.tsx"
  - "js/app/packages/app/component/app-sidebar/favorites-section.tsx"
  - "js/app/packages/app/component/command/FavoritesCommands.tsx"
  - "js/app/packages/app/util/favorites.ts"
  - "js/app/packages/queries/preview/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/favorite.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/favoriteName.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/.sqlx/query-125c32f6efd3f81dbd4a01e20aeb668399f153c44c0ac147af1612cac86f1360.json"
  - "rust/cloud-storage/.sqlx/query-6f3e5a9da9b4b7707fe669543cca05cee88e530856bb0e1c8512c973b8bc9574.json"
  - "rust/cloud-storage/.sqlx/query-fc23180cd6d21a0a22ad0414c440d41068e04bc1e8a1a64d52382dc2e47be889.json"
  - "rust/cloud-storage/favorites/src/domain/models.rs"
  - "rust/cloud-storage/favorites/src/inbound/axum_router.rs"
  - "rust/cloud-storage/favorites/src/outbound/pg_favorites_repo.rs"
  - "rust/cloud-storage/favorites/src/outbound/pg_favorites_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix(favorites): use preview for favorites name resolution

[#4541](https://github.com/macro-inc/macro/pull/4541), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

Favorites used stored display names without resolving them through the entity preview
query.

## Fix

`js/app/packages/app/util/favorites.ts` uses item previews to name favorites, including
the owning channel for message favorites. `FavoriteIcon.tsx` renders the other
participant's avatar for DM favorites, and the sidebar, command menu, and drag overlay
use the updated presentation.

## How it was found

_not recorded_

## Prevention

The diff updates `rust/cloud-storage/favorites/src/outbound/pg_favorites_repo/tests.rs`.

## Prior art

None found.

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
source: backfilled
---

# fix(favorites): let users favorite channels they can view

[#8777](https://github.com/macro-inc/macro/pull/8777), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

Favoriting a channel always fails. The UI shows "Failed to update favorites", and the GraphQL `setFavorite` mutation returns `not authorized to update favorites`.

Production evidence (Datadog, `cloud-storage-service`, sampled spans from Oct 12–24):

- All 29 sampled channel adds failed in `favorites::domain::mutation_service::set_favorite` with `you do not have access to this entity` (`FavoritesError::Unauthorized`). None succeeded. They came from 11 distinct users, including user@example.com (for example, trace `f0cc05d25af14c48bcbbab1a460bba4a`, 2026-10-24 17:58 UTC).
- Document and email-thread adds over the same window succeeded, including Teo's.
- PostHog autocapture shows Teo clicking "Favorite" on a channel page at 17:57:21 and 17:58:03 UTC. Those clicks line up with his two failing `set_favorite` spans.

Root cause: the favorites authorizer mints `EntityAccessReceipt<ViewAccessLevel>` through `generate_entity_access_receipt`, which calls `get_entity_permission`. For channels, that returns `EntityPermission::ChannelRole` or `ChannelViewOnly`. `ViewAccessLevel` only accepts `EntityPermission::AccessLevel`, so every channel add is denied, even for the channel owner.

- GraphQL `setFavorite` has rejected channels since it shipped (#6215; the earlier GraphQL path also required `ViewAccessLevel`).
- The REST add used to work for channel participants, because `get_access_level` returns `AccessLevel::View` for them.
- `enable-graphql-soup` went from internal users to 30% (Oct 11), then 60% (Oct 15), then 100% (Oct 22), which moved everyone onto the failing path.
- #8361 (Oct 20) then switched the REST extractor to `get_entity_permission` for channels, so REST channel adds fail the same way. Its test fake returns an `AccessLevel` from that call, which hid the problem.

## Fix

```
setFavorite(channel) → authorize_favorite → generate_entity_access_receipt::<T>
                                               └ get_entity_permission → ChannelRole { Member }
before: T = ViewAccessLevel  → AccessLevel only        → Unauthorized
after:  T = FavoriteView     → ViewAccessLevel || ViewOnly → receipt
```

`FavoriteView` has the same shape as `messages::MessageView`. Items still need at least View access. Channels accept view-only or any participant role, which is the existing `ViewOnly` marker.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

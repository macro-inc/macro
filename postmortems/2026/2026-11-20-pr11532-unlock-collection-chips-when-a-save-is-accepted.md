---
pr: 11532
title: "fix(property): unlock collection chips when a save is accepted locally"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/hooks/useEntityProperties.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
severity: user-facing
source: backfilled
---

# fix(property): unlock collection chips when a save is accepted locally

[#11532](https://github.com/macro-inc/macro/pull/11532), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Adding or removing a value on a side-panel collection property (Contacts, Companies, Depends On, Relevant Docs, Subtasks) kept the new chip's spinner and the whole row locked until the server had committed the write and a network reread had finished. Writes go through the durable client mutation queue, which sends them strictly in order, so a write queued behind an older stuck one is not sent until that one clears. The row then spun for as long as the queue was held: tens of seconds to minutes, with the row's Add and remove controls disabled. Select properties such as Status and Priority never had this problem because they show the optimistic value and do not lock.

## Fix

The bulk property save already knows the moment each write is accepted locally (written to the cache and placed in the queue). Its input gains an optional `onAccepted` callback that fires once at that point; without a cache it fires when the requests finish.

`EntityCollectionProperty` uses it to settle the row:

- The spinner and row lock last only until acceptance. The accepted values stay on screen through the existing confirmed-values overlay until the query reflects them.
- The promise the row returns to `Property.Root` settles at acceptance too, so an open picker closes then and does not keep its own copy of the values while the write waits. The commit and what follows it run in the background.
- A save that fails after acceptance puts the stored values back and rereads them from the server. It does not touch the row lock, which by then may belong to a later save or a row removal. The existing failure toast and cache rollback are unchanged.
- A later save of the same row owns the row's state; an older save finishing does nothing to it. Saves of one property already coalesce in the queue by a stable id.

After a committed save the row no longer rereads the server when the normalized cache maintains it: the cache's own write is current, and a network read can return a lagging replica's older value. Rows the cache does not maintain (REST-backed properties, uncached clients) reread as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx`
- `apps/web/src/lib/queries/properties/graphql/entity.test.ts`

## Prior art

_not recorded_

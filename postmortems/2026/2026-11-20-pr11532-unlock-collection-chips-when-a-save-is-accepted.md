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
source: enriched
---

# fix(property): unlock collection chips when a save is accepted locally

[#11532](https://github.com/macro-inc/macro/pull/11532), merged 2026-11-20.

## Symptom

Saving a collection property kept its chips spinning and the row locked through the server commit and reread.

## Root cause

The collection row's save promise settled only after the mutation and refresh, even when the cache had already accepted the write.

## Fix

The bulk mutation exposes `onAccepted` and `EntityCollectionProperty.tsx` settles its row and picker at acceptance. The overlay keeps accepted values visible until the query reflects them, with a reread when needed.

## How it was found

_not recorded_

## Prevention

`EntityCollectionProperty.test.tsx` and `queries/properties/graphql/entity.test.ts` cover local acceptance and settlement.

## Prior art

- [#9124](https://github.com/macro-inc/macro/pull/9124): Kept picked property values visible while saving.

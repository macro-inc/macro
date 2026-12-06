---
pr: 517
title: "fix [tasks] - bunch of bug fixes"
date: 2025-12-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
  - "js/app/packages/block-md/component/InlineProperties.tsx"
severity: user-facing
source: enriched
---

# fix [tasks] - bunch of bug fixes

[#517](https://github.com/macro-inc/macro/pull/517), merged 2025-12-09.

## Symptom

Mark as Done treated task rows as documents. The front-matter properties panel also used the document entity type for tasks.

## Root cause

`createNavigationEntityListShortcut` in `SoupContext.tsx` keyed property types by `entity.type`, but task entities are documents with a task subtype. `FrontMatterProperties` independently hardcoded `DOCUMENT`.

## Fix

Use `isTaskEntity` to resolve `TASK` before the document case in `SoupContext.tsx`, and reuse that mapping for the completion action. Pass the computed `entityType` into `PropertiesProvider` in `FrontMatterProperties.tsx` and remove `InlineProperties.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

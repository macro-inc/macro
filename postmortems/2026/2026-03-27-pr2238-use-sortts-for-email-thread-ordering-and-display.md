---
pr: 2238
title: "fix(soup): use sortTs for email thread ordering and display"
date: 2026-03-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/entity/src/extractors/entity-timestamp.tsx"
  - "js/app/packages/entity/src/types/entity.ts"
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(soup): use sortTs for email thread ordering and display

[#2238](https://github.com/macro-inc/macro/pull/2238), merged 2026-03-27.

## Symptom

Email threads in the entity list displayed incorrect timestamps and could appear in the wrong order.

## Root cause

The frontend used update, creation, or view times while the backend ordered emails by its effective sort timestamp.

## Fix

`transform-utils.ts` populates optional `EntityBase.sortTs` from the email response. The list sort comparators, `SoupViewList`, and `EntityTimestamp` prefer it when present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

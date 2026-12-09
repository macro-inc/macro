---
pr: 11563
title: "fix(crm): focus an already open record from a list row's reference pill"
date: 2026-11-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/extractors-property/entity-reference-properties.test.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-reference-properties.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): focus an already open record from a list row's reference pill

[#11563](https://github.com/macro-inc/macro/pull/11563), merged 2026-11-20.

## Symptom

Clicking a company or contact pill could briefly activate its already-open split and then return focus to the source list.

## Root cause

Pill presses and overflow-menu dismissal focused controls in the source split, overriding navigation's activation.

## Fix

Use `useSplitNavigationHandler` for pills. After choosing an overflow row, release trigger focus and focus the destination split, with Shift supported for new splits.

## How it was found

_not recorded_

## Prevention

Cover focus transfer in `apps/web/src/features/entity/extractors-property/entity-reference-properties.test.tsx`.

## Prior art

None found.

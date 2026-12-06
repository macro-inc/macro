---
pr: 5540
title: "fix(dynamic-ui): delete the stat and card widgets"
date: 2026-08-10
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/Gallery.tsx"
  - "apps/web/src/features/dynamic-ui/render.tsx"
  - "apps/web/src/features/dynamic-ui/schema.ts"
  - "apps/web/src/features/dynamic-ui/toolSchema.ts"
  - "apps/web/src/features/dynamic-ui/widget.ts"
  - "apps/web/src/features/dynamic-ui/widgets/Card.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/Stat.tsx"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): delete the stat and card widgets

[#5540](https://github.com/macro-inc/macro/pull/5540), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove the Stat and Card renderers from `features/dynamic-ui/widgets/`. Remove their gallery examples, schema variants, tool schema entries, and dispatch cases.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

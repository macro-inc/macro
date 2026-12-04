---
pr: 4058
title: "fix(soup): items loading before initialize"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): items loading before initialize

[#4058](https://github.com/macro-inc/macro/pull/4058), merged 2026-06-12.

## Symptom

Soup items could load before the view was initialized.

## Root cause

Soup initialization in `soup-view.tsx` ran in `onMount`, after the initial render.

## Fix

Initialization now runs in a `createRenderEffect` before items mount. A local guard keeps it one-time.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

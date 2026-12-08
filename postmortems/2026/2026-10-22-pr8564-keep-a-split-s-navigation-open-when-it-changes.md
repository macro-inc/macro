---
pr: 8564
title: "fix(view-shell): keep a split's navigation open when it changes view"
date: 2026-10-22
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: enriched
---

# fix(view-shell): keep a split's navigation open when it changes view

[#8564](https://github.com/macro-inc/macro/pull/8564), merged 2026-10-22.

## Symptom

Switching views in a secondary split could close navigation the user had just opened.

## Root cause

 `ViewShell` kept the secondary split's collapsed setting in per-view state, initialized
collapsed on each mount.

## Fix

`apps/web/src/components/app/split-layout/components/SplitPanel.tsx` stores the setting
in panel context. `apps/web/src/components/view-shell/ViewShell.tsx` reads it across
view changes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.test.tsx` covers keeping the secondary
split's navigation choice when its view changes.

## Prior art

None found.

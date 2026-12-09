---
pr: 9830
title: "fix(view-shell): remember every sidebar's resized width"
date: 2026-11-05
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/constants.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "apps/web/src/features/external-view/external-view-skeleton.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(view-shell): remember every sidebar's resized width

[#9830](https://github.com/macro-inc/macro/pull/9830), merged 2026-11-05.

## Symptom

Most workspace sidebars reset to their default width after switching views or reloading.

## Root cause

`ViewShell.Aside` kept the resized width in state local to the mounted aside. Chat had its own separate persistence.

## Fix

`ViewShell.tsx` saves the width under each view's existing aside preference key. The Channels view removes its separate width state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.test.tsx` covers per-view restoration after remount and fitting saved widths.

## Prior art

None found.

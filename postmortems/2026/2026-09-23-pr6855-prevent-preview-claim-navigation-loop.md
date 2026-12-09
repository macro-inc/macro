---
pr: 6855
title: "fix(web): prevent preview claim navigation loop"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
severity: user-facing
source: enriched
---

# fix(web): prevent preview claim navigation loop

[#6855](https://github.com/macro-inc/macro/pull/6855), merged 2026-09-23.

## Symptom

Updating Drive detail preview selection could repeat navigation.

## Root cause

A reactive caller could subscribe to internal claim state through `createPreviewSelectionGuard.ts`, and claiming a preview changed that state during the call.

## Fix

The guard reads and handles claims within `untrack`. `drive-detail-navigation.tsx` scopes its effect to changes in the active target.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/createPreviewSelectionGuard.test.tsx` checks that the calling effect does not subscribe to internal claims.

## Prior art

None found.

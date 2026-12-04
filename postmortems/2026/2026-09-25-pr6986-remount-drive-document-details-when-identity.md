---
pr: 6986
title: "fix(web): remount Drive document details when identity changes"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/route.tsx"
severity: user-facing
source: enriched
---

# fix(web): remount Drive document details when identity changes

[#6986](https://github.com/macro-inc/macro/pull/6986), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

Drive document routes did not define an identity-based remount key.

## Fix

In `drive-view/route.tsx`, build a remount key from the block type and document ID. Apply it to the root, folder, and tab document detail routes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

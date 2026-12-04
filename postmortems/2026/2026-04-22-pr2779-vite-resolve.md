---
pr: 2779
title: "fix: vite resolve"
date: 2026-04-22
area: "repo"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix: vite resolve

[#2779](https://github.com/macro-inc/macro/pull/2779), merged 2026-04-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createAppViteConfig` in `js/app/packages/app/vite.base.ts` moves a configured resolve path up one parent directory.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

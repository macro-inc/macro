---
pr: 3243
title: "fix(mobile): loading block"
date: 2026-05-13
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): loading block

[#3243](https://github.com/macro-inc/macro/pull/3243), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue on mobile where navigating to a block with `loading: true` would fail to replace the block once the content is ready, resulting in an infinite loading spinner. This PR skips over that code path by awaiting the content upfront, which doesn't look as cool but it works

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

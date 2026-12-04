---
pr: 4952
title: "fix: vite should ignore tauri build directories"
date: 2026-07-17
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/vite.base.ts"
severity: user-facing
source: enriched
---

# fix: vite should ignore tauri build directories

[#4952](https://github.com/macro-inc/macro/pull/4952), merged 2026-07-17.

## Symptom

Vite watched Tauri build output directories.

## Root cause

The watcher configuration in `apps/web/vite.base.ts` lacked an ignore pattern for the `target` path segment.

## Fix

The watcher adds an ignore pattern for `target` directories. It handles both forward and backslash path separators.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 9953
title: "fix(web): drop an empty re-export of a missing auth module"
date: 2026-11-06
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/auth/index.ts"
severity: user-facing
source: enriched
---

# fix(web): drop an empty re-export of a missing auth module

[#9953](https://github.com/macro-inc/macro/pull/9953), merged 2026-11-06.

## Symptom

A local Vite 8 build trial failed with `UNRESOLVED_IMPORT` in the auth queries barrel.

## Root cause

The barrel re-exported an empty set from a nonexistent `./mutations` module. Rolldown resolved the path even though the earlier transform dropped the export.

## Fix

Delete the empty re-export from `apps/web/src/lib/queries/auth/index.ts`. The barrel's exported API stays the same.

## How it was found

The failure occurred in a local Vite 8 trial build.

## Prevention

No new regression test added.

## Prior art

None found.

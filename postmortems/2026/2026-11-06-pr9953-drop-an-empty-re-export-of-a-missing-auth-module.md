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
source: backfilled
---

# fix(web): drop an empty re-export of a missing auth module

[#9953](https://github.com/macro-inc/macro/pull/9953), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

`apps/web/src/lib/queries/auth/index.ts` has `export {} from './mutations'`, and `./mutations` doesn't exist. The line exports nothing. Vite 6's esbuild transform drops an empty re-export, so builds pass. Rolldown, which Vite 8 uses, resolves it and fails the build with `UNRESOLVED_IMPORT`. That was seen in a local trial build, not merged.

## Fix

Remove the line. It exported no names, so no import changes. Type check and the auth query tests pass.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

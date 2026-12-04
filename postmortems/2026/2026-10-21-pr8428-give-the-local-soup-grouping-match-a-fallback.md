---
pr: 8428
title: "fix(web): give the local soup grouping match a fallback"
date: 2026-10-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.ts"
severity: user-facing
source: backfilled
---

# fix(web): give the local soup grouping match a fallback

[#8428](https://github.com/macro-inc/macro/pull/8428), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

`localSoupGroupKeys` in `grouped-local-projection.ts` matches on the grouping field with a bare `.exhaustive()`. The FE-35 ast-grep rule rejects that in query code (a bare `.exhaustive()` throws at runtime on a field a newer server adds), so since #8298 landed every PR fails the **Conventions Status Check** on this line.

## Fix

`.exhaustive(() => undefined)`: an unknown grouping field keeps the server's group key, the same conservative answer the function already gives for groupings it cannot evaluate locally. `just check`, the ast-grep rule on the file, and the web type check pass.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

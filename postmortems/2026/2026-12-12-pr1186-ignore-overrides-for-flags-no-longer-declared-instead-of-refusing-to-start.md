---
pr: 1186
title: "fix(flagpig): ignore overrides for flags no longer declared instead of refusing to start"
date: 2026-12-12
area: "flagpig"
crates:
  - "flagpig"
paths:
  - ".agents/skills/feature-flags/SKILL.md"
  - "tooling/flagpig/AGENTS.md"
  - "tooling/flagpig/dashboard.html"
  - "tooling/flagpig/src/cli.ts"
  - "tooling/flagpig/src/flagpig.test.ts"
  - "tooling/flagpig/src/main.ts"
  - "tooling/flagpig/src/palette.ts"
  - "tooling/flagpig/src/server.ts"
  - "tooling/flagpig/src/store.ts"
severity: internal
source: written
---

# fix(flagpig): ignore overrides for flags no longer declared instead of refusing to start

[#1186](https://github.com/macro-inc/macro-internal/pull/1186).

## Symptom

After a flag was deleted from `feature-flags.json`, a local stack whose
`feature-flags.json.local` (or `FLAGPIG_ON`/`FLAGPIG_OFF`) still named it
could not start flagPig, and a running flagPig refused every reload of the file.

## Root cause

`readOverrides` threw on any key not in `feature-flags.json`, treating a stale
saved override like a malformed file; `main.ts` exits 1 on that and `reload()`
rejected the whole file for one key. The file outlives flag deletions, so this
state is normal, not an error.

## Fix

Undeclared keys in the file and the startup lists are ignored and reported by
`Store.warning()` (log, `/api/status`, `?detail=1`, CLI status, dashboard). A
save writes only declared keys, so the stale ones leave the file.

## How it was found

Code reading of `tooling/flagpig/src/store.ts` and `main.ts`.

## Prevention

Tests in `tooling/flagpig/src/flagpig.test.ts` construct a Store from a file
with a removed key, reload one, and start with one in `FLAGPIG_ON`.

## Prior art

#959 introduced the strict file read; no earlier postmortem covers flagPig.

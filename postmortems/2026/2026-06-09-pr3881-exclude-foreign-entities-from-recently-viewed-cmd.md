---
pr: 3881
title: "fix(soup): exclude foreign entities from recently-viewed Cmd-K menu"
date: 2026-06-09
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/recently-viewed.ts"
severity: user-facing
source: backfilled
---

# fix(soup): exclude foreign entities from recently-viewed Cmd-K menu

[#3881](https://github.com/macro-inc/macro/pull/3881), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Foreign entities (today only GitHub PRs) leak into the Cmd-K recently-viewed menu, which can't navigate to them yet, so they're just noise. This adds a foreign-entity filter matching the nil UUID to the global recently-viewed-at soup call, excluding them all. Temporary, mirroring #3876 — remove once Cmd-K supports foreign entities.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

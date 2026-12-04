---
pr: 2380
title: "fix: tanstack query initial value undefined despite cached data"
date: 2026-04-06
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/patches/%40tanstack%2Fsolid-query%405.90.3.patch"
severity: user-facing
source: enriched
---

# fix: tanstack query initial value undefined despite cached data

[#2380](https://github.com/macro-inc/macro/pull/2380), merged 2026-04-06.

## Symptom

A Solid Query consumer could initially receive undefined even when the query observer had a result.

## Root cause

`useBaseQuery` created the Solid resource without seeding it from the available observer result.

## Fix

`js/app/package.json` pins Solid Query to 5.90.3 and applies a patch to its development and production builds. The resource takes `observerResult` as its initial value when the observer has finished loading.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

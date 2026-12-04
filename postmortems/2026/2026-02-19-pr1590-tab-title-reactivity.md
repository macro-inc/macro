---
pr: 1590
title: "fix: tab title reactivity"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix: tab title reactivity

[#1590](https://github.com/macro-inc/macro/pull/1590), merged 2026-02-19.

## Symptom

A tab could continue displaying the title of the previous split content.

## Root cause

`layoutManager.ts` cleared the cached split display name only in the replace path.

## Fix

Move the cache entry removal to the shared split-content update. This clears the old title whenever the content changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

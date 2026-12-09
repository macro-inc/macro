---
pr: 13063
title: "fix(search): keep phone Search from crashing while a filter is typed"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
severity: user-facing
source: enriched
---

# fix(search): keep phone Search from crashing while a filter is typed

[#13063](https://github.com/macro-inc/macro/pull/13063), merged 2026-12-02.

## Symptom

Phone Search could crash while typing a filter and show a generic fatal error screen.

## Root cause

Name results read a non-keyed Solid `Match` accessor during the same reactive update that ended it. Depending on subscription order, readers could run before teardown and throw a stale read error.

## Fix

Read the name query from the same memo that drives the match in `MobileSearchResults.tsx`. Retain its last value when the match ends so late reads remain valid.

## How it was found

The exception was “Stale read from <Match>” from `setQuery`.

## Prevention

Add a same-update teardown case in `MobileSearchResults.test.tsx`.

## Prior art

None found.

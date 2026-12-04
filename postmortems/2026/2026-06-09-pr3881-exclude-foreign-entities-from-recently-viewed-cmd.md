---
pr: 3881
title: "fix(soup): exclude foreign entities from recently-viewed Cmd-K menu"
date: 2026-06-09
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/recently-viewed.ts"
severity: user-facing
source: enriched
---

# fix(soup): exclude foreign entities from recently-viewed Cmd-K menu

[#3881](https://github.com/macro-inc/macro/pull/3881), merged 2026-06-09.

## Symptom

Command-K's recently viewed menu listed foreign entities it could not open.

## Root cause

The global recently viewed Soup arguments excluded calls and companies but had no
foreign-entity exclusion.

## Fix

`js/app/packages/queries/soup/recently-viewed.ts` adds a foreign-entity ID filter with
`NIL_UUID`. It also uses that constant for the existing exclusions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3876](https://github.com/macro-inc/macro/pull/3876): Uses the same temporary foreign-entity exclusion.

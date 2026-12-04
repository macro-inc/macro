---
pr: 2448
title: "fix[mobile soup]: missing sender names"
date: 2026-04-08
area: "unknown"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix[mobile soup]: missing sender names

[#2448](https://github.com/macro-inc/macro/pull/2448), merged 2026-04-08.

## Symptom

Channel previews in mobile Soup could miss the sender's name.

## Root cause

`NarrowInboxLayout` in `ListEntity.tsx` checked whether the sender-name accessor existed and did not check its resolved first name.

## Fix

Read `firstName()` inside the preview expression. Prepend the bold sender label only when the accessor returns a name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

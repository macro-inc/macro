---
pr: 4517
title: "fix(md): use keyed iteration for discussion threads"
date: 2026-07-06
area: "md"
crates: []
paths:
  - "js/app/package.json"
  - "js/app/packages/core/comments/discussion/Discussion.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(md): use keyed iteration for discussion threads

[#4517](https://github.com/macro-inc/macro/pull/4517), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

`Discussion.tsx` iterated threads and replies with identity-based `For` loops.

## Fix

Use `Key` keyed by ID for both lists. The row renderers read updated items through accessors while retaining the row for the same ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

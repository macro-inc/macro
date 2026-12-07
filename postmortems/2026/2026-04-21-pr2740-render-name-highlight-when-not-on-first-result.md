---
pr: 2740
title: "fix(search): render name highlight when not on first result"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): render name highlight when not on first result

[#2740](https://github.com/macro-inc/macro/pull/2740), merged 2026-04-21.

## Symptom

The search sidebar could show an unhighlighted document name when the document matched by both content and name.

## Root cause

`getSearchData` in `transform-utils.ts` read `highlight.name` only from the first result, which could be a content match without a name highlight.

## Fix

The transformer finds the first result carrying a name highlight and uses that value. A preceding content match no longer prevents the name match from being displayed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

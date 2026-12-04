---
pr: 2965
title: "fix(soup): truncate long sender names and overflowing call snippets"
date: 2026-04-30
area: "soup"
crates: []
paths:
  - "js/app/packages/core/util/searchHighlight.tsx"
  - "js/app/packages/entity/src/components/DisplayName.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
severity: user-facing
source: enriched
---

# fix(soup): truncate long sender names and overflowing call snippets

[#2965](https://github.com/macro-inc/macro/pull/2965), merged 2026-04-30.

## Symptom

Long sender names could overflow list rows, and a highlighted match near the end of a call snippet could be clipped.

## Root cause

`DisplayName.tsx` had no character limit, `windowSearchMatch` did not reserve space for the match in its budget, and `CallWideContent` silently clipped overflow.

## Fix

`DisplayName` adds a 30-character default limit with an ellipsis. `searchHighlight.tsx` subtracts the visible match length from its context budget, and `call.tsx` gives the snippet ellipsis truncation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

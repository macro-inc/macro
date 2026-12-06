---
pr: 1208
title: "fix(recip-selector): fix incorrect logic for merging freshsort and kobalte fuzzy"
date: 2026-01-27
area: "recip-selector"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(recip-selector): fix incorrect logic for merging freshsort and kobalte fuzzy

[#1208](https://github.com/macro-inc/macro/pull/1208), merged 2026-01-27.

## Symptom

_not recorded_

## Root cause

`RecipientSelector.tsx` used the same fresh-sort ranking for initial options and typed input, after mixing in custom recipients.

## Fix

Create a recipient memo with raw options, normalized email addresses, and the initial fresh-sort result. The options memo uses that sorted list before appending custom users, and uses the email set for deduplication.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

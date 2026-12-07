---
pr: 2413
title: "fix(email): show full sender name when it starts with \"The\""
date: 2026-04-07
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/util/name.ts"
severity: user-facing
source: enriched
---

# fix(email): show full sender name when it starts with "The"

[#2413](https://github.com/macro-inc/macro/pull/2413), merged 2026-04-07.

## Symptom

Email sender names beginning with “The ” were shortened to “The.”

## Root cause

`getFirstName` in `block-email/util/name.ts` applied the usual first-word extraction to those names.

## Fix

The function checks for the prefix case-insensitively and returns the full name without trailing commas. Other names continue through first-name extraction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

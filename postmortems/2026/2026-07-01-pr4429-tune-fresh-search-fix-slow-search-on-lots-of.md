---
pr: 4429
title: "fix(recipient-selector): tune fresh-search, fix slow search on lots of contacts"
date: 2026-07-01
area: "recipient-selector"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(recipient-selector): tune fresh-search, fix slow search on lots of contacts

[#4429](https://github.com/macro-inc/macro/pull/4429), merged 2026-07-01.

## Symptom

Recipient search slowed down with many candidates.

## Root cause

_not recorded_

## Fix

Tune the freshness and brevity weights in `RecipientSelector.tsx` and favor people while a search is active. Include channel view and interaction timestamps in the ranking.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

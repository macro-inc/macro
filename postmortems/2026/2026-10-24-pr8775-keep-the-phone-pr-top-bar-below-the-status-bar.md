---
pr: 8775
title: "fix(reviews): keep the phone PR top bar below the status bar"
date: 2026-10-24
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsPrDetail.tsx"
severity: user-facing
source: enriched
---

# fix(reviews): keep the phone PR top bar below the status bar

[#8775](https://github.com/macro-inc/macro/pull/8775), merged 2026-10-24.

## Symptom

On iOS, the pull request detail top bar drew underneath the status bar.

## Root cause

The touch top bar in the standalone and Reviews hosts did not reserve the mobile content inset.

## Fix

Add inset-based top padding in `PrDetail.tsx` and `ReviewsPrDetail.tsx`. Reset the inherited inset in the detail body to avoid reserving it twice.

## How it was found

A user reported the overlapping top bar.

## Prevention

No new regression test added.

## Prior art

None found.

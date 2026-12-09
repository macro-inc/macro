---
pr: 4613
title: "fix(empty states): reduce empty state top padding on mobile"
date: 2026-07-08
area: "empty states"
crates: []
paths:
  - "js/app/packages/ui/components/EmptyStatePanel.tsx"
severity: user-facing
source: enriched
---

# fix(empty states): reduce empty state top padding on mobile

[#4613](https://github.com/macro-inc/macro/pull/4613), merged 2026-07-08.

## Symptom

Empty-state content could overflow the visible area on short mobile screens.

## Root cause

`EmptyStatePanel.tsx` reserved 28 percent for the top spacer even on mobile, where the outer wrapper also supplied a top inset.

## Fix

`EmptyStatePanel` uses an 8 percent top spacer on mobile. The reduced spacing leaves more room for the content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 513
title: "Fix: Display names not showing in mentions menu for channel users"
date: 2025-12-09
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageReactions.tsx"
severity: user-facing
source: backfilled
---

# Fix: Display names not showing in mentions menu for channel users

[#513](https://github.com/macro-inc/macro/pull/513), merged 2025-12-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The second call to `idToDisplayName` would queue up a possible invalid id, like just the email fallback that `useDisplayName` returns while the resource is loading, which would lead to the entire fetch call for names to fail with a 422

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

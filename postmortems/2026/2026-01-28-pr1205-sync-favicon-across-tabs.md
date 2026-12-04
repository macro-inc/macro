---
pr: 1205
title: "fix(favicon): sync favicon across tabs"
date: 2026-01-28
area: "favicon"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/ReactiveFavicon.tsx"
  - "js/app/packages/app/util/favicon.ts"
severity: user-facing
source: enriched
---

# fix(favicon): sync favicon across tabs

[#1205](https://github.com/macro-inc/macro/pull/1205), merged 2026-01-28.

## Symptom

The unread badge on the favicon could differ between tabs.

## Root cause

`ReactiveFavicon.tsx` updated badge state from notifications and focus events within each tab, with no shared channel between tabs.

## Fix

`ReactiveFavicon` broadcasts badge changes when notifications arrive and when the badge clears. Receiving tabs apply the message to their own favicon.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

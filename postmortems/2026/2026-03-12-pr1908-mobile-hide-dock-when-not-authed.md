---
pr: 1908
title: "fix[mobile]: hide dock when not authed"
date: 2026-03-12
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: hide dock when not authed

[#1908](https://github.com/macro-inc/macro/pull/1908), merged 2026-03-12.

## Symptom

The mobile dock could appear on sign-in routes or while signed out.

## Root cause

The mobile dock guard in `Layout.tsx` checked device mode and virtual keyboard visibility only.

## Fix

The dock guard also requires an authenticated user. It excludes routes listed in `AUTH_URLS`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 1070
title: "fix(userId): fix improper userId import"
date: 2026-01-19
area: "userid"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(userId): fix improper userId import

[#1070](https://github.com/macro-inc/macro/pull/1070), merged 2026-01-19.

## Symptom

_not recorded_

## Root cause

`block-channel/component/BaseInput.tsx` imported `useUserId` from the GraphQL client.

## Fix

Switch the `useUserId` import to `queries/auth/user-info`. The channel composer now uses the auth query's user-ID hook.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

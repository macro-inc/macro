---
pr: 4365
title: "fix(email): init email link for new users who skip the login route"
date: 2026-06-29
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: enriched
---

# fix(email): init email link for new users who skip the login route

[#4365](https://github.com/macro-inc/macro/pull/4365), merged 2026-06-29.

## Symptom

New users who reached the app already authenticated could finish signup with no provisioned inbox.

## Root cause

The email initialization call was wired into individual login and signup callbacks. Redirecting straight into the app bypassed those callbacks.

## Fix

In `app/component/Root.tsx`, call `initAndStartEmailSync` from `InitialInteractiveOnboardingModal` for authenticated users with an incomplete tutorial. Guard against repeating the call for the same user and accept `AlreadyInitialized` if a login callback already provisioned the link.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

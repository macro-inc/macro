---
pr: 4896
title: "fix(email): show \"me\" in soup email rows when all participants are the current user"
date: 2026-07-15
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
severity: user-facing
source: backfilled
---

# fix(email): show "me" in soup email rows when all participants are the current user

[#4896](https://github.com/macro-inc/macro/pull/4896), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

The soup email row renders the thread's participants (`EntityEmailParticipants`), not the backend's `senderName`. `resolveParticipants` filters out any participant matching the current user's email, and its `"me"` fallback only fired when the list had exactly one participant. With two duplicate own-address rows, the special case was skipped and the filter removed everything, leaving the label empty.

## Fix

Email threads in the soup emails tab showed no sender name when every participant on the thread is the current user — e.g. self-to-self threads, or multi-inbox accounts where the backend returns duplicate rows of the user's own address.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

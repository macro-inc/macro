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
source: enriched
---

# fix(email): show "me" in soup email rows when all participants are the current user

[#4896](https://github.com/macro-inc/macro/pull/4896), merged 2026-07-15.

## Symptom

Soup email rows showed a blank participant label for self-to-self threads with duplicate self entries.

## Root cause

`resolveParticipants` removed every self entry but only supplied the “me” fallback when the original list had one member.

## Fix

Move the fallback after filtering in `entity-email-participants.tsx`. If the result is empty and the original list included the current user, emit one label reading “me.”

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2390
title: "fix(email): wrong profile picture on messages due to Index reuse"
date: 2026-04-06
area: "email"
crates: []
paths:
  - "js/app/packages/core/component/UserIcon.tsx"
severity: user-facing
source: enriched
---

# fix(email): wrong profile picture on messages due to Index reuse

[#2390](https://github.com/macro-inc/macro/pull/2390), merged 2026-04-06.

## Symptom

Email messages could show the wrong sender photo after the message list updated or paginated.

## Root cause

The indexed list reused component instances across messages, but `useProfilePictureUrl` captured the sender identity when the picture component was created.

## Fix

Key both identity branches in `UserIcon.tsx`. Changes to the user ID or email now recreate `ProfilePicture` and its lookup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

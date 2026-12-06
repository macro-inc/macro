---
pr: 401
title: "fix: Unable to create thread for message with deleted reply"
date: 2025-12-01
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
severity: user-facing
source: enriched
---

# fix: Unable to create thread for message with deleted reply

[#401](https://github.com/macro-inc/macro/pull/401), merged 2025-12-01.

## Symptom

Trying to reply to a channel message whose existing replies had all been deleted did nothing.

## Root cause

`shouldShowFirstReply` in `MessageContainer.tsx` checked whether `threadChildren` was absent. A defined empty array failed that check even though it had no remaining replies.

## Fix

`shouldShowFirstReply` now checks `threadChildren?.length`. Both missing and empty child lists allow the first-reply UI to appear when the thread view has an active reply.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

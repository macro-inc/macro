---
pr: 13728
title: "fix(channels): point a self-DM at notifications instead"
date: 2026-12-04
area: "channels"
crates:
  - "channels"
  - "sdk"
paths:
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/users/user.ts"
severity: user-facing
source: written
---

# fix(channels): point a self-DM at notifications instead

[#13728](https://github.com/macro-inc/macro/pull/13728), merged 2026-12-04.

## Symptom

Routines asked to "remind me with a direct message" failed with `400 recipient_id cannot be the same as the user_id`, and most of them then gave up without delivering the reminder. Over 7 days, 88 sessions hit this, and only 10 recovered by sending a notification.

## Root cause

A routine runs as its owner, so a DM to the owner is a DM to yourself. `DmPair::new` rejects that pair correctly. But the 400's text and the `dm()` TSDoc named no alternative, so the agent never learned that `macro.notifications.send` is how to reach its own user.

## Fix

The self-pair 400 now says a DM needs someone else and names `macro.notifications.send` with the item as `link`. `User.dm()` and `macro.channels.dm()` say the same in their TSDoc.

## How it was found

The daily agent-session sweep found a reminder routine that failed this way. A read-only count on the replica then showed the 400 across many owners, almost all of them routine runs.

## Prevention

`get_or_create_dm_rejects_self_pair` pins the new message. Not yet covered: routines saved as Ask AI "message me" steps instead of a code step that calls `notifications.send`. A save-time check could catch those.

## Prior art

None found. `2026-11-05-pr9341` changed when DMs are created, not self-pairs.

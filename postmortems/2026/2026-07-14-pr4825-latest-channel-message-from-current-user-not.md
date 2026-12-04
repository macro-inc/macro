---
pr: 4825
title: "fix(inbox): latest channel message from current user not shown after sending message"
date: 2026-07-14
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/channel/message.ts"
severity: user-facing
source: enriched
---

# fix(inbox): latest channel message from current user not shown after sending message

[#4825](https://github.com/macro-inc/macro/pull/4825), merged 2026-07-14.

## Symptom

After sending a top-level channel message, the sender could still see the old latest message or channel position in Soup.

## Root cause

`useSendMessageMutation` relied on the incoming notification to refresh the Soup entity, and the sender does not receive it.

## Fix

Refetch and invalidate the channel Soup entity on a successful top-level send in `lib/queries/channel/message.ts`. The branch skips thread replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

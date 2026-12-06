---
pr: 1308
title: "fix(channels): missing nonce for attachments"
date: 2026-02-04
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/message.ts"
severity: user-facing
source: enriched
---

# fix(channels): missing nonce for attachments

[#1308](https://github.com/macro-inc/macro/pull/1308), merged 2026-02-04.

## Symptom

Attachments added optimistically could appear again when the channel WebSocket event arrived.

## Root cause

`useSendMessageMutation` registered the optimistic ID only under `ChannelNonceKeys.MESSAGE`, while the server echoed it for both message and attachment events.

## Fix

`registerMessageNonces` in `queries/channel/message.ts` registers the message nonce and also the attachment nonce when the message has attachments. This lets the attachment event deduplicate the optimistic entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1302](https://github.com/macro-inc/macro/pull/1302): fixed optimistic insertion of channel attachments.

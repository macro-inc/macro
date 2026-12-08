---
pr: 1034
title: "fix(referencium): fix channel message params, temp hide broken soup doc shared notifications"
date: 2026-01-15
area: "referencium"
crates: []
paths:
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/util/channels.ts"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(referencium): fix channel message params, temp hide broken soup doc shared notifications

[#1034](https://github.com/macro-inc/macro/pull/1034), merged 2026-01-15.

## Symptom

Channel links could fail to target the intended message or thread. Sharing an item in a channel could also produce a duplicate notification without a message target.

## Root cause

`References.tsx` and `channels.ts` built links with hard-coded query keys. The patch notes that document-share notifications were associated with the channel and lacked a message ID.

## Fix

The link builders now use the channel constants for message and thread query keys. `EntityWithEverything.tsx` temporarily filters the `channel_message_document` event from Soup notifications.

## How it was found

A code comment in the diff records the duplicate notifications and missing message IDs.

## Prevention

No new regression test added.

## Prior art

None found.

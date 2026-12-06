---
pr: 1931
title: "fix(channels): optimistic static attachments duplication"
date: 2026-03-12
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/queries/channel/tests/channel-optimistic.test.ts"
severity: user-facing
source: enriched
---

# fix(channels): optimistic static attachments duplication

[#1931](https://github.com/macro-inc/macro/pull/1931), merged 2026-03-12.

## Symptom

A channel message could show duplicate attachments after its optimistic send was reconciled.

## Root cause

`replaceOptimisticMessage` in `queries/channel/message.ts` always reassigned optimistic attachments to the server message ID, even when the cache already held authoritative attachments for that ID.

## Fix

Check for server attachments before reconciling the IDs. Drop the optimistic attachments if authoritative ones exist, or transfer them to the real message ID otherwise.

## How it was found

_not recorded_

## Prevention

`queries/channel/tests/channel-optimistic.test.ts` covers reconciliation when the real message already has server attachments.\x00

## Prior art

None found.

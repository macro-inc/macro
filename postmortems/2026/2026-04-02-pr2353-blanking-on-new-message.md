---
pr: 2353
title: "fix(new-channels): blanking on new message"
date: 2026-04-02
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/queries/channel/channel-messages.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): blanking on new message

[#2353](https://github.com/macro-inc/macro/pull/2353), merged 2026-04-02.

## Symptom

The channel message list could go blank when a new message arrived.

## Root cause

`Channel.tsx` rebuilt the index as a fresh object with a fresh key array whenever query data changed.

## Fix

`createMessageIndex` in `queries/channel/channel-messages.ts` reconciles message keys into a persistent store. It exposes separate accessors for keys, ordered items, and ID lookup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2355
title: "fix(new-channels): updates not applying to messages"
date: 2026-04-02
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
severity: user-facing
source: enriched
---

# fix(new-channels): updates not applying to messages

[#2355](https://github.com/macro-inc/macro/pull/2355), merged 2026-04-02.

## Symptom

Channel message updates could fail to reach the rendered message.

## Root cause

In `channel/Channel/Channel.tsx`, `messageById` memoized the result of `messageIndex.byId()`.

## Fix

Replace that memo with a plain accessor that reads the index on demand. Consumers now read through to the current message index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

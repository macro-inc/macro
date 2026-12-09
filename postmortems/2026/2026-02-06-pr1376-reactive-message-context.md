---
pr: 1376
title: "fix(channels): reactive message context"
date: 2026-02-06
area: "channels"
crates: []
paths:
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix(channels): reactive message context

[#1376](https://github.com/macro-inc/macro/pull/1376), merged 2026-02-06.

## Symptom

Message controls and layout could retain old values when a message's focus, position, or deletion state changed.

## Root cause

`core/component/Message.tsx` copied reactive props into context as values at initialization.

## Fix

Pass accessors for the message state in the context. Invoke them in consumers such as `TopBar` so they react to prop updates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

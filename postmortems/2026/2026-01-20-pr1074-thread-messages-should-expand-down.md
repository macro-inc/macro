---
pr: 1074
title: "fix(email): thread messages should expand down"
date: 2026-01-20
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(email): thread messages should expand down

[#1074](https://github.com/macro-inc/macro/pull/1074), merged 2026-01-20.

## Symptom

Expanding a message in an email thread could move the top of the message out of view, making the message appear to expand upward.

## Root cause

The expansion setter in `block-email/component/EmailContext.tsx` changed expanded state without compensating for the resulting height change in the reversed message list.

## Fix

The new handler captures the old scroll offset and height, toggles expansion, and adjusts the offset in a microtask. `MessageList.tsx` derives whether a row is expanded from its stored state and whether it is the last or a new message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1014](https://github.com/macro-inc/macro/pull/1014): Addressed viewport jumps in the email thread.

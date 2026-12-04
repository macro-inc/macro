---
pr: 513
title: "Fix: Display names not showing in mentions menu for channel users"
date: 2025-12-09
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageReactions.tsx"
severity: user-facing
source: enriched
---

# Fix: Display names not showing in mentions menu for channel users

[#513](https://github.com/macro-inc/macro/pull/513), merged 2025-12-09.

## Symptom

Display names were missing from the channel mentions menu when a batched lookup failed with HTTP 422.

## Root cause

For a single reaction, `MessageReactions` in `js/app/packages/block-channel/component/Message/MessageReactions.tsx` passed an already resolved display string back to `idToDisplayName`. A loading fallback could therefore enter the shared lookup batch as an invalid user ID.

## Fix

The single-reactor tooltip returns the value already produced by mapping the reactor IDs. This avoids enqueueing a second lookup using a display string.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

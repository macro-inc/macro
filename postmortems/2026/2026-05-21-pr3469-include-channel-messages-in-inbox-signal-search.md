---
pr: 3469
title: "fix(search): include channel messages in inbox signal search results"
date: 2026-05-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/predicates.ts"
severity: user-facing
source: enriched
---

# fix(search): include channel messages in inbox signal search results

[#3469](https://github.com/macro-inc/macro/pull/3469), merged 2026-05-21.

## Symptom

Inbox Signal search could omit channel-message hits returned by the backend.

## Root cause

`notDoneFilter` in `filters/predicates.ts` used the synthetic channel-message ID to look up notifications, which are stored under the parent channel ID.

## Fix

`notificationLookupEntity` translates channel-message hits to their parent channel. Both `notDoneFilter` and `unreadFilter` use the translated key.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

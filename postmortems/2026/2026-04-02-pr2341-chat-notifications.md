---
pr: 2341
title: "fix(ai): Chat notifications"
date: 2026-04-02
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(ai): Chat notifications

[#2341](https://github.com/macro-inc/macro/pull/2341), merged 2026-04-02.

## Symptom

Chat notifications did not trigger a refresh of the affected chat in Soup.

## Root cause

`useSoupNotificationInvalidators` in `soup-view.tsx` had no handler for notifications on chat entities.

## Fix

`soup-view.tsx` handles chat notifications by refetching and invalidating the chat entity and invalidating its notifications. `ChatInput.tsx` also removes the model name from the send hint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

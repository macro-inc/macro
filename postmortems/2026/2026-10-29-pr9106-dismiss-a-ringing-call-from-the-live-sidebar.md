---
pr: 9106
title: "fix(calls): dismiss a ringing call from the Live sidebar"
date: 2026-10-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/live-calls-sidebar.tsx"
  - "apps/web/src/features/meetings/components/live-calls-sidebar.test.tsx"
  - "apps/web/src/features/meetings/components/live-calls-sidebar.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): dismiss a ringing call from the Live sidebar

[#9106](https://github.com/macro-inc/macro/pull/9106), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A channel call that rings for you also appears in the Chat sidebar's Live
section, and that row only offered Join. Declining lived on the conversation
row further down, so from the most visible place the ring could not be
stopped.

## Fix

- `LiveCallsSidebar` takes an optional `onDismiss` and a per-row `ringing`
  flag; ringing rows show a Dismiss button in the trailing lane, following
  `ViewSidebar.TreeItem`'s overlay-control pattern.
- The Chat sidebar marks channel-call rows that are in the incoming-call store
  as ringing and dismisses through `dismissIncomingCallEverywhere`, the same
  path as the conversation row's Decline: the ring stops in every tab and on
  other devices, and the row stays in Live with Join.
- Quick-call invitations are unchanged; their incoming popup already has
  Decline.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/meetings/components/live-calls-sidebar.test.tsx`

## Prior art

_not recorded_

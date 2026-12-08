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
source: enriched
---

# fix(calls): dismiss a ringing call from the Live sidebar

[#9106](https://github.com/macro-inc/macro/pull/9106), merged 2026-10-29.

## Symptom

A ringing call in Chat's Live section offered Join but provided no way to stop the ring from that row.

## Root cause

`LiveCallsSidebar` had no per-row ringing state or dismiss control.

## Fix

Pass ringing state from the incoming-call store and show Dismiss on eligible Live rows. Reuse `dismissIncomingCallEverywhere` from the conversation decline action.

## How it was found

_not recorded_

## Prevention

`meetings/components/live-calls-sidebar.test.tsx` checks that Dismiss appears only for ringing calls and does not select the row.

## Prior art

None found.

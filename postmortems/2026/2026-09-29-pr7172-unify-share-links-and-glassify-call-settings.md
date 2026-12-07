---
pr: 7172
title: "fix(calls): unify share links and glassify call settings"
date: 2026-09-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/ActiveCallLink.tsx"
  - "apps/web/src/features/channel/Call/CallControls/CallControlBar.tsx"
  - "apps/web/src/features/channel/Call/tests/active-call-link.test.tsx"
  - "apps/web/src/features/meetings/components/meeting-copy-button.tsx"
  - "apps/web/src/lib/queries/call/meetings.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calls): unify share links and glassify call settings

[#7172](https://github.com/macro-inc/macro/pull/7172), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

`ActiveCallLink` managed its own requested, copied and error states alongside the meeting share UI.

## Fix

Reuse `MeetingCopyButton` in `ActiveCallLink.tsx`. Keep the call-link query disabled until an explicit copy action and refresh the call settings styling.

## How it was found

_not recorded_

## Prevention

Add `features/channel/Call/tests/active-call-link.test.tsx` for the new share control.

## Prior art

None found.

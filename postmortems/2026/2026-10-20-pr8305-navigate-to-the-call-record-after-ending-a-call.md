---
pr: 8305
title: "fix(calls): navigate to the call record after ending a call"
date: 2026-10-20
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/call-exit.ts"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-exit-navigation.test.tsx"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
  - "apps/web/src/features/meetings/context/meeting-navigation.ts"
  - "apps/web/src/features/meetings/context/meeting-session.ts"
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "apps/web/src/features/meetings/meeting-router.tsx"
  - "apps/web/src/features/meetings/new-meeting-route.tsx"
  - "apps/web/src/features/meetings/primitives/meeting-navigation.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-navigation.ts"
  - "apps/web/src/features/meetings/primitives/meeting-session.ts"
  - "apps/web/src/features/meetings/views/meeting-page-auth.test.tsx"
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): navigate to the call record after ending a call

[#8305](https://github.com/macro-inc/macro/pull/8305), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Hanging up a meeting returned to Home regardless of whether the call ended or other participants remained connected.

## Fix

- Open the call record when the server confirms the last participant's hangup ended the call.
- Return participants leaving an ongoing call to its channel, Calendar for scheduled calls, or Calls for instant calls. Guests return to Macro without opening a private record.
- Preserve the call ID through cleanup and prevent delayed responses from redirecting users after they navigate elsewhere.
- Update the call-navigation guide and add regression coverage for destinations, cleanup, and stale navigation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-exit-navigation.test.tsx`
- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`
- `apps/web/src/features/meetings/primitives/meeting-navigation.test.ts`
- `apps/web/src/features/meetings/views/meeting-page-auth.test.tsx`

## Prior art

_not recorded_

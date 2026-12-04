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
source: enriched
---

# fix(calls): navigate to the call record after ending a call

[#8305](https://github.com/macro-inc/macro/pull/8305), merged 2026-10-20.

## Symptom

Hanging up sent the user to Home even when a call record was ready or the ongoing call belonged to another view.

## Root cause

The leave path did not return the server's `callEnded` result and could lose call identity during cleanup.

## Fix

Preserve call identity and surface the result from `call-lifecycle.ts`. Use `call-exit.ts` to select the record or the appropriate ongoing-call destination, and guard against a stale response redirecting after navigation.

## How it was found

_not recorded_

## Prevention

`channel/Call/tests/call-exit-navigation.test.tsx`, `call-lifecycle.test.ts`, and `meetings/primitives/meeting-navigation.test.ts` cover destinations and cleanup.

## Prior art

None found.

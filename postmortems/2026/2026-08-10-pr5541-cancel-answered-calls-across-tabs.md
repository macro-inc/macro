---
pr: 5541
title: "fix(calls): cancel answered calls across tabs"
date: 2026-08-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/sidebar/incoming-calls.ts"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/call-resolution.ts"
  - "apps/web/src/features/channel/Call/tests/call-resolution.test.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
  - "apps/web/src/lib/queries/call/call.ts"
severity: user-facing
source: enriched
---

# fix(calls): cancel answered calls across tabs

[#5541](https://github.com/macro-inc/macro/pull/5541), merged 2026-08-10.

## Symptom

Answering an incoming call in one tab could leave incoming-call UI active in another tab.

## Root cause

The incoming call and notifier paths had no shared cross-tab call resolution.

## Fix

`incoming-calls.ts` and `CallStartedNotifier.tsx` publish and observe call resolutions. The call join path uses the signed-in user so the other tabs can dismiss the resolved call.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/tests/call-resolution.test.ts` adds call resolution coverage.

## Prior art

None found.

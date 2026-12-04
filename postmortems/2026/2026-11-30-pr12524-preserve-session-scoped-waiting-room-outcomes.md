---
pr: 12524
title: "fix(calls): preserve session-scoped waiting-room outcomes"
date: 2026-11-30
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx"
  - "apps/web/src/features/channel/Call/tests/use-call.test.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): preserve session-scoped waiting-room outcomes

[#12524](https://github.com/macro-inc/macro/pull/12524), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Follow up to #12507. Waiting-room failures could belong to a different
session, disappear on remount, or obscure a successful join from another
control.

## Fix

- Scope shared join failures to the selected session and restore them when
  the same waiting room remounts.
- Keep retry errors local to their attempted session and prefer the live
  view once that selected session connects.
- Keep another active session out of the selected waiting room's media.
- Distinguish active-call conflicts and pending joins from ended sessions
  and connection failures, without requesting replacement tokens.
- Extend existing call regressions and update the call navigation guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`
- `apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx`
- `apps/web/src/features/channel/Call/tests/use-call.test.ts`

## Prior art

_not recorded_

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
source: enriched
---

# fix(calls): preserve session-scoped waiting-room outcomes

[#12524](https://github.com/macro-inc/macro/pull/12524), merged 2026-11-30.

## Symptom

A call waiting room could show an error from another session, lose an error after remount, or obscure a successful join.

## Root cause

The waiting-room error and active media state were not consistently keyed to the selected call. Retry errors could outlive the attempted selection.

## Fix

Associate persisted and local join failures with the call ID in `ChannelCallTab.tsx` and `use-call.ts`. Prefer connected media for the selected call and distinguish conflicts and pending joins from ended calls.

## How it was found

_not recorded_

## Prevention

Extend `call-lifecycle.test.ts`, `channel-call-auto-join.test.tsx`, and `use-call.test.ts`.

## Prior art

- [#12507](https://github.com/macro-inc/macro/pull/12507): Introduced opening sidebar live calls in the waiting room.

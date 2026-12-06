---
pr: 8693
title: "fix(calls): open the record when the last participant leaves a channel call"
date: 2026-10-26
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
severity: user-facing
source: enriched
---

# fix(calls): open the record when the last participant leaves a channel call

[#8693](https://github.com/macro-inc/macro/pull/8693), merged 2026-10-26.

## Symptom

Leaving an inline channel call as the last participant could leave the user in Messages instead of opening the recording.

## Root cause

Media teardown fired the provider's participant departure before the explicit server leave. The server had already archived the call, so the leave returned 404 without `callEnded`.

## Fix

In `call-lifecycle.ts`, send the server leave before disconnecting media for an explicit hangup. Retain the existing native-end cleanup order.

## How it was found

The PR body records reproducing the issue in dev.

## Prevention

`call-lifecycle.test.ts` covers leave ordering around media teardown.

## Prior art

- [#8305](https://github.com/macro-inc/macro/pull/8305): added navigation to the call recording after a completed leave.

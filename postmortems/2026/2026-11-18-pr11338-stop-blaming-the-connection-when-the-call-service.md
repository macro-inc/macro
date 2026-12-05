---
pr: 11338
title: "fix(call): stop blaming the connection when the call service fails"
date: 2026-11-18
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
severity: user-facing
source: enriched
---

# fix(call): stop blaming the connection when the call service fails

[#11338](https://github.com/macro-inc/macro/pull/11338), merged 2026-11-18.

## Symptom

A call service error on Start or Join told the user to check their connection.

## Root cause

In `call-lifecycle.ts`, `joinFailureMessage` used the connection message for server responses as well as transport failures.

## Fix

Classify typed server responses and show action-specific retry copy for Start and Join. Keep the connection copy for response-free transport errors.

## How it was found

A browser run compared injected HTTP 500 and network-aborted requests.

## Prevention

Add Start and Join failures and a typed network failure in `features/channel/Call/tests/call-lifecycle.test.ts`.

## Prior art

None found.

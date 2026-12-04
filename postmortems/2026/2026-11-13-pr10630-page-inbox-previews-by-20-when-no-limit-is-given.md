---
pr: 10630
title: "fix(email): page inbox previews by 20 when no limit is given"
date: 2026-11-13
area: "email"
crates:
  - "email"
  - "sdk"
paths:
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/previews/test.rs"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/tests/email-inbox-paging.test.ts"
severity: user-facing
source: backfilled
---

# fix(email): page inbox previews by 20 when no limit is given

[#10630](https://github.com/macro-inc/macro/pull/10630), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The inbox preview route (`GET /email/threads/previews/cursor/{view}`) documents a default `limit` of 20 but used 1 when the caller sent none, and the SDK's `macro.email.inbox()` sent none unless `pageSize` was passed. A program iterating an inbox therefore made one HTTP request and one inbox query per thread: 201 requests for a 200-thread inbox. A request without a limit now gets 20, and the SDK always names its page size (50 by default, capped at the route's 500), so the same inbox takes 5 requests.

Callers that omit the limit: only the SDK iterator, which is what agent code-mode programs use. The web app (and the mobile app, which is the same client) always sends a limit, so nothing changes for them; `email_service_client`'s external wrapper for this route has no callers.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/email-inbox-paging.test.ts`

## Prior art

_not recorded_

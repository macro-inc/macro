---
pr: 11301
title: "fix(passwords): tell a service 503 from an unreachable gateway"
date: 2026-11-19
area: "passwords"
crates:
  - "web"
paths:
  - "apps/web/src/features/passwords/components/failure-notice.tsx"
  - "apps/web/src/features/passwords/components/item-detail.tsx"
  - "apps/web/src/features/passwords/context/passwords-context.tsx"
  - "apps/web/src/features/passwords/primitives/vault.ts"
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "apps/web/src/features/passwords/tests/unreachable.test.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/passwords.ts"
  - "docs/agent-guide/passwords.md"
severity: user-facing
source: backfilled
---

# fix(passwords): tell a service 503 from an unreachable gateway

[#11301](https://github.com/macro-inc/macro/pull/11301), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Since #10953, every 502, 503 and 504 response reads as "Can't reach Macro. Check your connection.". A real 503 from DSS then looks like the viewer's network failing, for example when the OpenBao provider is unavailable or a team namespace is missing.

## Fix

- Only these cases are **unreachable**:
  - no answer: the fetch threw
  - 502
  - 504
- **503** maps to a new `serviceUnavailable` failure, which shows "Passwords is temporarily unavailable. Try again in a minute."
  - If the body carries a known vault code, that code wins. For example, `folder_missing` still reads as folder missing.
  - DSS's own 503 always has the body `{"code":"vault_unavailable"}`. A 503 with no body falls back to `SERVICE_UNAVAILABLE`.
- Where the new failure shows:
  - the list's stale notice (Retry works for both cases), via `vault.connectionProblem()`, which replaces `unreachable()`
  - the username row
  - the failure alerts
- Imports retry a 503 as `server_error`.
- `passwords.request` now records the fixed error code on its span.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/passwords/tests/source.test.ts`
- `apps/web/src/features/passwords/tests/unreachable.test.tsx`

## Prior art

_not recorded_

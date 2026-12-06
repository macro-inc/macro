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
source: enriched
---

# fix(passwords): tell a service 503 from an unreachable gateway

[#11301](https://github.com/macro-inc/macro/pull/11301), merged 2026-11-19.

## Symptom

A readable HTTP 503 from Passwords could be shown as a message to check the user's
connection.

## Root cause

The error mapper grouped 503 with unreachable gateway responses.

## Fix

`apps/web/src/features/passwords/queries/source.ts` distinguishes a received 503 and
preserves specific vault error codes. The vault state and view show service
unavailability separately, and imports treat it as a retryable server error.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/passwords/tests/source.test.ts` and `unreachable.test.tsx` cover
response mapping and distinct notices.

## Prior art

- [#10953](https://github.com/macro-inc/macro/pull/10953): Introduces the unreachable-service presentation.

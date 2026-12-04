---
pr: 10953
title: "fix(passwords): say when Macro can't be reached instead of a generic failure"
date: 2026-11-16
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

# fix(passwords): say when Macro can't be reached instead of a generic failure

[#10953](https://github.com/macro-inc/macro/pull/10953), merged 2026-11-16.

## Symptom

Selecting a cached password while the app was unreachable showed a generic action failure or Username unavailable.

## Root cause

`queries/source.ts` grouped network and gateway failures with item errors, although basic item fields could still render from cache.

## Fix

The password source maps network failures and gateway 502–504 responses to `unreachable`. `failure-notice.tsx` explains the connection failure, and `vault.ts` retries by refreshing the list and reselecting the item.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/passwords/tests/source.test.ts` and `unreachable.test.tsx` cover failure classification and recovery.

## Prior art

None found.

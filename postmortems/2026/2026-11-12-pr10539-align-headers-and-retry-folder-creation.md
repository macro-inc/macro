---
pr: 10539
title: "fix(passwords): align headers and retry folder creation"
date: 2026-11-12
area: "passwords"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/passwords/browser-test/vault.browser.e2e.ts"
  - "apps/web/src/features/passwords/browser-test/vault.tsx"
  - "apps/web/src/features/passwords/components/new-item-menu.tsx"
  - "apps/web/src/features/passwords/components/vault-sidebar.tsx"
  - "apps/web/src/features/passwords/primitives/vault.ts"
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/route-views.tsx"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "apps/web/src/features/passwords/tests/vault.test.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/passwords.ts"
  - "docs/agent-guide/passwords.md"
severity: user-facing
source: backfilled
---

# fix(passwords): align headers and retry folder creation

[#10539](https://github.com/macro-inc/macro/pull/10539), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Passwords reserved an empty desktop header and hid failed folder creation.

## Fix

- Reuse the composable split frame across loading, error, empty, and loaded states.
- Keep New focused on items and create folders through folder navigation.
- Offer a one-shot Retry that preserves the original name and parent, and clears the failure toast.
- Keep one active folder editor on touch layouts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/passwords/browser-test/vault.browser.e2e.ts`
- `apps/web/src/features/passwords/browser-test/vault.tsx`
- `apps/web/src/features/passwords/tests/source.test.ts`
- `apps/web/src/features/passwords/tests/vault.test.tsx`

## Prior art

_not recorded_

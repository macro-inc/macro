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
source: enriched
---

# fix(passwords): align headers and retry folder creation

[#10539](https://github.com/macro-inc/macro/pull/10539), merged 2026-11-12.

## Symptom

Passwords showed an empty desktop header in some states, and failed folder creation offered no recovery action.

## Root cause

_not recorded_

## Fix

Reuse the composable split frame across loading, error, empty, and loaded states. Offer a one-shot folder creation retry that preserves the name and parent, and limit touch layouts to one active folder editor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

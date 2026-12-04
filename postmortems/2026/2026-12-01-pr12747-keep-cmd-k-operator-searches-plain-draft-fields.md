---
pr: 12747
title: "fix(search): keep Cmd+K operator searches, plain draft fields, and search the typed words when extraction fails"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/core/input.test.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.test.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): keep Cmd+K operator searches, plain draft fields, and search the typed words when extraction fails

[#12747](https://github.com/macro-inc/macro/pull/12747), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/fixture.tsx`
- `apps/web/src/features/universal-input/core/input.test.ts`
- `apps/web/src/features/universal-input/primitives/universal-input.test.ts`

## Prior art

_not recorded_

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
source: enriched
---

# fix(search): keep Cmd+K operator searches, plain draft fields, and search the typed words when extraction fails

[#12747](https://github.com/macro-inc/macro/pull/12747), merged 2026-12-01.

## Symptom

Long operator queries could become disabled drafts in Command-K. Extracted fields could contain stray Markdown escapes, and search could stay disabled after extraction failed.

## Root cause

The desktop promotion check counted operator text, extracted fields inherited the composer's escaping, and failed extraction had no plain search fallback.

## Fix

Use the operator-aware promotion check in `CommandMenu.tsx` and unescape non-body suggestions in `applySuggestions`. Fall back to the typed search text without stale filters after extraction failure.

## How it was found

A development comparison reproduced the operator, escape, and extraction failure cases.

## Prevention

`apps/web/src/features/universal-input/core/input.test.ts` and `browser-test/command-drafts.browser.e2e.ts` cover draft extraction and search fallback.

## Prior art

- [#12487](https://github.com/macro-inc/macro/pull/12487): It changed submission of edited Search for text in the same flow.

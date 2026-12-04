---
pr: 10484
title: "fix(markdown): keep the discussion at standard width in wide mode"
date: 2026-11-12
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-md/browser-test/wide-mode.browser.e2e.ts"
  - "apps/web/src/features/block-md/browser-test/wide-mode.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(markdown): keep the discussion at standard width in wide mode

[#10484](https://github.com/macro-inc/macro/pull/10484), merged 2026-11-12.

## Symptom

Turning on Markdown wide mode also stretched the discussion header, thread and composer.

## Root cause

The `DocumentDiscussion` was rendered directly inside the document content column, so it inherited the wider layout.

## Fix

Center the discussion within a standard-width wrapper in `Notebook.tsx`. Keep the same discussion column in both document width modes.

## How it was found

_not recorded_

## Prevention

Extend `features/block-md/browser-test/wide-mode.browser.e2e.ts` to check the signed-in Discussion layout.

## Prior art

- [#10402](https://github.com/macro-inc/macro/pull/10402): Introduced the wide document column.

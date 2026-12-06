---
pr: 8840
title: "fix(notifications): remove the prompt region's body:has rule that lags typing"
date: 2026-10-26
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/index.html"
  - "apps/web/src/lib/core/component/Toast/browser-test/main.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/prompt.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/vite.config.ts"
  - "docs/agent-guide/settings.md"
  - "rules/ast-grep/tsx-no-document-has-selector.yml"
severity: user-facing
source: enriched
---

# fix(notifications): remove the prompt region's body:has rule that lags typing

[#8840](https://github.com/macro-inc/macro/pull/8840), merged 2026-10-26.

## Symptom

Typing became slow across several app composers.

## Root cause

A document-wide `body:has()` selector made Chrome recalculate styles when the composer measurement probe was inserted or removed on updates.

## Fix

Remove the selector from both prompt regions in `ToastRegion.tsx`. Remove the browser test that required the old prompt hiding behavior.

## How it was found

A user performance profile attributed the pause to the probe measurement. A headless browser benchmark reproduced the selector cost.

## Prevention

No new regression test added.

## Prior art

- [#8641](https://github.com/macro-inc/macro/pull/8641): introduced a document-wide selector to hide the prompt.
- [#8707](https://github.com/macro-inc/macro/pull/8707): extended the prompt hiding selector.

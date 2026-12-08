---
pr: 8707
title: "fix(notifications): keep persistent prompts off popovers and the touch composer"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/index.html"
  - "apps/web/src/lib/core/component/Toast/browser-test/main.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/prompt.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/vite.config.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep persistent prompts off popovers and the touch composer

[#8707](https://github.com/macro-inc/macro/pull/8707), merged 2026-10-24.

## Symptom

The browser-notifications prompt covered the desktop calendar RSVP controls and a mobile email attachment pill.

## Root cause

The mobile prompt container only hid for `aria-modal=true`, which missed Kobalte dialogs and popovers. The desktop region and full-frame composer had no equivalent suppression.

## Fix

`ToastRegion.tsx` hides persistent prompts around dialogs, popovers, drawers, and surfaces marked `data-holds-prompts`. `email-compose.tsx` marks its full-frame composer.

## How it was found

A development walkthrough showed the prompt covering the RSVP row and attachment pill.

## Prevention

`Toast/browser-test/prompt.browser.e2e.ts` checks prompt suppression across overlay types.

## Prior art

- [#8641](https://github.com/macro-inc/macro/pull/8641): Hid the mobile prompt while a drawer was open.

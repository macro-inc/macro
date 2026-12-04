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
source: backfilled
---

# fix(notifications): remove the prompt region's body:has rule that lags typing

[#8840](https://github.com/macro-inc/macro/pull/8840), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Typing in any composer (channel, comment, AI chat, agent) became very laggy after #8641 and #8707. Those PRs hid the persistent prompt region with a Tailwind class that compiles to `body:has([role=dialog],[role=alertdialog],[data-holds-prompts]:not([inert],[inert] *))`.

While any `body:has()` rule is in the stylesheet, Chrome restyles the whole document on every element insertion or removal. Text and class changes are unaffected. `createComposerLayout` inserts and removes a measuring probe on every editor update. With the rule present, each probe forces a full-document style recalc. A user profile showed 1.85 s spent at the probe's `getBoundingClientRect()` while typing.

Measured in headless Chrome with the production CSS, a real Lexical editor and the probe code verbatim:

| DOM elements | probe measure, with rule | without | keydown → next frame, with rule | without |
|---|---|---|---|---|
| 5k | 28 ms | 0.6 ms | 61 ms | 4.5 ms |
| 20k | 120 ms | 0.6 ms | 255 ms | 11 ms |
| 50k | 340 ms | 0.6 ms | 720 ms | 32 ms |

Every variant of the selector costs the same, including #8641's original `body:has([aria-modal=true])` and a version without `:not()`. The cost is paid even when no prompt is showing, so the selector has to leave the stylesheet entirely.

## Fix

- `ToastRegion.tsx`: removes the `in-[body:has(...)]:hidden` class from both prompt regions. Prompts no longer step aside for dialogs, popovers or `data-holds-prompts` surfaces. That behavior isn't worth a document-wide restyle on every DOM insertion.
- Removes the prompt-region browser regression and the guide text (`apps/web/AGENTS.md`, `.agents/rules/web/mobile.md`, `docs/agent-guide/settings.md`) that described the step-aside behavior.
- `rules/ast-grep/tsx-no-document-has-selector.yml`: rejects `html`, `body` or `:root` anchored `:has()` selectors in `apps/web` string literals, so the regression can't come back through a Tailwind arbitrary variant.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/Toast/browser-test/index.html`
- `apps/web/src/lib/core/component/Toast/browser-test/main.tsx`
- `apps/web/src/lib/core/component/Toast/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/Toast/browser-test/prompt.browser.e2e.ts`
- `apps/web/src/lib/core/component/Toast/browser-test/vite.config.ts`

## Prior art

_not recorded_

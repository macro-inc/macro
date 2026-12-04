---
pr: 8282
title: "fix(channels): keep list previews inert and accessible"
date: 2026-10-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/desktop.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/mobile.png"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep list previews inert and accessible

[#8282](https://github.com/macro-inc/macro/pull/8282), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Links and mentions inside channel-list and Home previews can intercept clicks intended to open the surrounding conversation. Applying `inert` to those previews must also preserve message content for screen readers.

## Fix

- Make wide/narrow channel rows and channel, message, and quoted-thread Home previews display-only while keeping opened conversations interactive.
- Expose the parsed message text, including link labels and mention names, once outside the inert visual subtree.
- Add renderer regression coverage and a reproducible Chromium fixture using the real row/card components, native accessibility tree, mouse, keyboard, and phone/tablet touch interactions.
- Update the channel interaction guide.

Browser proof uses synthetic data and production components: [desktop screenshot](https://github.com/macro-inc/macro/blob/peter/inert-preview/apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/desktop.png) · [phone screenshot](https://github.com/macro-inc/macro/blob/peter/inert-preview/apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/mobile.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/desktop.png`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/mobile.png`

## Prior art

_not recorded_

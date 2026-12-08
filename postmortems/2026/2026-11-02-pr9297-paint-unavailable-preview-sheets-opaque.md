---
pr: 9297
title: "fix(mentions): paint unavailable preview sheets opaque"
date: 2026-11-02
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/lib/core/component/AccessErrorViews/Unauthorized.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/DocumentPreviewSheet.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(mentions): paint unavailable preview sheets opaque

[#9297](https://github.com/macro-inc/macro/pull/9297), merged 2026-11-02.

## Symptom

Page text showed through the no-access sheet for an unavailable mention on mobile.

## Root cause

The mention preview used the translucent default fill from `MobileDrawer.Content`.

## Fix

Add an opaque fill option in `MobileDrawer.tsx` and opt into it from the document preview sheet. Use a compact no-access card.

## How it was found

_not recorded_

## Prevention

Check the phone sheet's opacity in `unavailable-mention.browser.e2e.ts`.

## Prior art

- [#8757](https://github.com/macro-inc/macro/pull/8757): added the unavailable mention preview being restyled.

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
source: backfilled
---

# fix(mentions): paint unavailable preview sheets opaque

[#9297](https://github.com/macro-inc/macro/pull/9297), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Tapping a mention the viewer cannot open showed the no-access message on the translucent mobile-drawer glass fill, so page text showed through the card.

MACRO-4504

## Fix

Mention preview sheets on phones use `MobileDrawer`. The default fill is `bg-menu-glass` (12% transparent). This sheet now opts into an opaque menu fill, and the no-access state is a compact title card so the sheet hugs the message instead of stretching the full-page empty state.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts`

## Prior art

_not recorded_

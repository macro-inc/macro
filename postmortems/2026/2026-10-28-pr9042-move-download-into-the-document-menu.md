---
pr: 9042
title: "fix(docx): move download into the document menu"
date: 2026-10-28
area: "docx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
  - "apps/web/src/features/block-write/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-write/browser-test/fixture.tsx"
  - "apps/web/src/features/block-write/components/DocxToolbar.tsx"
  - "apps/web/src/features/block-write/primitives/create-docx-download.ts"
  - "apps/web/src/features/block-write/views/DocxEditorView.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(docx): move download into the document menu

[#9042](https://github.com/macro-inc/macro/pull/9042), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Keep DOCX file downloads with the other document actions in the three-dot menu.

## Fix

- Move Download .docx from the editor ribbon into the document menu on desktop and mobile.
- Preserve export of the current collaborative document and clear the download action when the editor unmounts.
- Update browser fixtures, download interactions, and the document guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-write/browser-test/collaboration.browser.e2e.ts`
- `apps/web/src/features/block-write/browser-test/fixture.tsx`

## Prior art

_not recorded_

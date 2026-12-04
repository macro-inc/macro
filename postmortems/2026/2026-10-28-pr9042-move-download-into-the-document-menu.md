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
source: enriched
---

# fix(docx): move download into the document menu

[#9042](https://github.com/macro-inc/macro/pull/9042), merged 2026-10-28.

## Symptom

The DOCX editor exposed download in its ribbon as well as the document action menu.

## Root cause

`DocxToolbar.tsx` owned a separate download button and callback.

## Fix

`DocxBlock.tsx` exposes the download action in the document menu, and `DocxToolbar` removes its duplicate. `DocxEditorView.tsx` supplies the mounted editor's live export for that action and clears it on unmount.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-write/browser-test/collaboration.browser.e2e.ts` and its fixture update the download interaction.

## Prior art

None found.

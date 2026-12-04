---
pr: 7599
title: "fix(md): use 'New Document' as placeholder, make home use reactive title"
date: 2026-10-06
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/block-md/component/MarkdownNameProvider.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentDownload.ts"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentTools.tsx"
  - "apps/web/src/features/block-md/definition.ts"
  - "apps/web/src/features/block-md/views/compose-document.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
severity: user-facing
source: enriched
---

# fix(md): use 'New Document' as placeholder, make home use reactive title

[#7599](https://github.com/macro-inc/macro/pull/7599), merged 2026-10-06.

## Symptom

Untitled Markdown documents could show different fallback titles across views.

## Root cause

Breadcrumbs and compose code used independent defaults such as Untitled and New Note.

## Fix

`block-md/definition.ts` sets the default to New Document, and `MarkdownDetailBreadcrumbItem.tsx` and `compose-document.tsx` use the shared block default. The patch also adds a Markdown download helper shared by the document tooling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

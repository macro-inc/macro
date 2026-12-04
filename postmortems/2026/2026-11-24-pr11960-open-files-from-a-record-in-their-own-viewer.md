---
pr: 11960
title: "fix(crm): open files from a record in their own viewer"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/components/view-shell/README.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/views/item-detail.test.tsx"
  - "apps/web/src/features/crm/views/item-detail.tsx"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): open files from a record in their own viewer

[#11960](https://github.com/macro-inc/macro/pull/11960), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since #9847, the CRM item view opened in the Markdown viewer every document whose detail hosts a touch header. That rule also matches PDFs, images, videos, canvases, code, CSV and unknown files, so opening one from a company's or contact's Files tab (email attachments included) showed "This document couldn't be displayed." `EntityDetail` now exports the rule it already uses to send notes, tasks, snippets and skills to `MarkdownDetail`, and the CRM item view uses it, so files open in their own viewers again and notes keep their hosted header on touch. Drive's detail stack, which kept its own copy of that list, uses the shared rule too.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/item-detail.test.tsx`

## Prior art

_not recorded_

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
source: enriched
---

# fix(crm): open files from a record in their own viewer

[#11960](https://github.com/macro-inc/macro/pull/11960), merged 2026-11-24.

## Symptom

Opening a PDF, image, or other file from a CRM record could fail in the Markdown viewer.

## Root cause

The CRM detail used the touch-header predicate to choose Markdown, though that predicate also matches other file types.

## Fix

`EntityDetail.tsx` exports `entityDetailOpensMarkdown`, and CRM and Drive detail use it for viewer selection. Files go to their type-specific viewers.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/item-detail.test.tsx` covers CRM file routing.

## Prior art

- [#9847](https://github.com/macro-inc/macro/pull/9847): introduced the CRM routing behavior that conflated the two predicates.

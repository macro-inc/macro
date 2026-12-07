---
pr: 12424
title: "fix(desktop): open Drive filtered to documents on g then d"
date: 2026-11-29
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-documents.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/features/drive-view/primitives/drive-search.ts"
severity: user-facing
source: enriched
---

# fix(desktop): open Drive filtered to documents on g then d

[#12424](https://github.com/macro-inc/macro/pull/12424), merged 2026-11-29.

## Symptom

G then D opened unfiltered Drive instead of the Documents view.

## Root cause

The sidebar link passed the filter in one-shot split params that could be read before the new content was active or dropped during resume.

## Fix

Pass the document type filter as Drive route search using `driveFacetsSearchUpdate`. Opening or resuming Drive through the shortcut now applies the explicit filter.

## How it was found

A native desktop reproduction observed the shortcut land on the bare Drive route.

## Prevention

Add navigation regressions in `components/app/app-sidebar/go-to-documents.test.ts`.

## Prior art

None found.

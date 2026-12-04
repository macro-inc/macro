---
pr: 9367
title: "fix(sharing): copy standalone item links"
date: 2026-11-02
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pdf/signal/location.test.ts"
  - "apps/web/src/features/block-pdf/signal/location.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(sharing): copy standalone item links

[#9367](https://github.com/macro-inc/macro/pull/9367), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Copying a file link from Drive can include the surrounding view and other
open splits instead of just the selected item. PDF location links can also
retain unrelated browser query parameters.

## Fix

- Let Drive's header and Share dialog use the existing standalone item
  link builder instead of copying the current browser URL.
- Build PDF location links from the document identity and selected
  location, preserving page coordinates and annotation targets without
  unrelated view parameters.
- Cover PDF links opened from another item and split layout, and document
  standalone file-link behavior in the Files guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pdf/signal/location.test.ts`

## Prior art

_not recorded_

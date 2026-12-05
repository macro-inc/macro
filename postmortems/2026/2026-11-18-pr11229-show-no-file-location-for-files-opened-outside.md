---
pr: 11229
title: "fix(drive): show no file location for files opened outside Drive"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/context/drive-context.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.test.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.ts"
  - "apps/web/src/features/drive-view/views/drive-breadcrumbs.tsx"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/drive-workspace.tsx"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(drive): show no file location for files opened outside Drive

[#11229](https://github.com/macro-inc/macro/pull/11229), merged 2026-11-18.

## Symptom

Documents opened from email, search, or other places outside Drive could incorrectly show My Files as their location.

## Root cause

Drive's root route served both My Files and external opens. `DriveDetailView` inferred a location from that route without checking the navigation origin.

## Fix

`drive-detail-navigation.tsx` marks opens originating in Drive lists and retains that state in the detail trail. `DriveDetailView.tsx` uses `showsLocation()` so only known list locations appear.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/drive-view/drive-detail-navigation.test.tsx` covers location handling across detail navigation.

## Prior art

- [#8074](https://github.com/macro-inc/macro/pull/8074): Routed files and other items into inline Drive detail.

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
source: enriched
---

# fix(sharing): copy standalone item links

[#9367](https://github.com/macro-inc/macro/pull/9367), merged 2026-11-02.

## Symptom

A file link copied from Drive could include the surrounding split layout. A PDF location link could also carry unrelated URL parameters.

## Root cause

The Drive copy action used the current view URL, and PDF location copying reused browser query state.

## Fix

Drive now uses the standalone item link builder. `block-pdf/signal/location.ts` builds the link from the document ID and selected page coordinates or annotation.

## How it was found

_not recorded_

## Prevention

`block-pdf/signal/location.test.ts` covers location links from another item and split layout.

## Prior art

None found.

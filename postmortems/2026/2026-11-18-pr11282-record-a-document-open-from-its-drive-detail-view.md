---
pr: 11282
title: "fix(drive): record a document open from its Drive detail view"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/internal/track-open.test.ts"
  - "apps/web/src/lib/core/internal/track-open.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(drive): record a document open from its Drive detail view

[#11282](https://github.com/macro-inc/macro/pull/11282), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

On desktop, documents open through Drive's detail views (`FileDetailLoadGate`) rather than `BlockLoader`. Those views sent only analytics, so opening a document never reached `track()`. That is the function that writes the open to the user's history and stamps the document's local `viewedAt`. As a result:

- the server never recorded the view, and the item's history entry kept its old time;
- the local recency stamp never ran;
- a document the user had just opened was not first in empty Cmd+K or in Recents.

This has been the case since the Drive detail views took over document opens.

## Fix

- **Drive detail views record the open.** `FileDetailLoadGate` records each loaded document once, through the same tracker `BlockLoader` uses: the history upsert, the optimistic `viewedAt`, and a refetch when the item is not yet known locally. That covers every host built on it:
  - the Markdown, PDF, Canvas, Code, Image, Video and other-file detail views;
  - tasks, snippets and skills, through `MarkdownDetail`;
  - the Home and CRM item hosts, through `EntityDetail`.
- **One helper for both callers.** `BlockLoader`'s lazy call to the tracker moved into `trackOpen` (`core/internal/track-open.ts`), and both callers use it. `BlockLoader` behaves as before: same signed-out gate, client accessor and error telemetry.
- `FileDetailLoadGate`'s `entityType` is now typed as a `BlockName`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/components/FileDetail.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/core/internal/track-open.test.ts`

## Prior art

_not recorded_

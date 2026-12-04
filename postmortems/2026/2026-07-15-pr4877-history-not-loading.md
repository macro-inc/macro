---
pr: 4877
title: "fix: history not loading"
date: 2026-07-15
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/app/side-panel/context.ts"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "bun.lock"
severity: user-facing
source: enriched
---

# fix: history not loading

[#4877](https://github.com/macro-inc/macro/pull/4877), merged 2026-07-15.

## Symptom

Opening the history accordion could show no history for a document that had prior sessions.

## Root cause

The provider only fetched history when its view was open, but the controls that open that view only appeared after sessions loaded.

## Fix

Expose accordion section state from `SidePanel.tsx` and call `history.requestLoad()` when History expands. Enable the history requests in `HistoryContext.tsx` when this load is requested.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

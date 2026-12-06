---
pr: 4945
title: "fix(md,suspense): add non suspense triggering reads to md HistoryContext"
date: 2026-07-16
area: "md,suspense"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
severity: user-facing
source: enriched
---

# fix(md,suspense): add non suspense triggering reads to md HistoryContext

[#4945](https://github.com/macro-inc/macro/pull/4945), merged 2026-07-16.

## Symptom

Reading Markdown history could suspend the side panel while history data was loading.

## Root cause

`HistorySectionContent` accessed history resources that could trigger Suspense instead of limiting those reads to resolved data.

## Fix

`HistoryContext.tsx` adds non-suspending reads for history data. `MarkdownSidePanelSections.tsx` shows an explicit skeleton while sessions load and then renders the history controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4877](https://github.com/macro-inc/macro/pull/4877): Earlier fix to history loading in the same components.

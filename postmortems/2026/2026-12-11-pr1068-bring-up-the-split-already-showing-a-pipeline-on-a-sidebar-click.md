---
pr: 1068
title: "fix(crm): bring up the split already showing a pipeline on a sidebar click"
date: 2026-12-11
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/navigation-adapter.test.ts"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr1068-bring-up-the-split-already-showing-a-pipeline-on-a-sidebar-click.md"
severity: user-facing
source: written
---

# fix(crm): bring up the split already showing a pipeline on a sidebar click

[#1068](https://github.com/macro-inc/macro-internal/pull/1068).

## Symptom

With a pipeline open in one split, a plain click on the same pipeline in another split's Customers sidebar opened it in that split too, so it showed twice. Shift-click and the right-click menu's Open in new split already brought the existing split up.

## Root cause

The sidebar's plain click called `selectPipeline`, which only switches the current split's tab and never asks whether another split shows the pipeline. Shift-click and the menu go through `openPipeline` with `allowDuplicate: false` and `focusShownPane: true`, so they yielded; the plain click was the one entry point outside the split-reuse contract.

## Fix

`focusShownPipeline` in `navigation-adapter.ts` asks `paneShowing` for a split other than the clicked one holding the pipeline's route. On desktop it activates the clicked split, then hands over through `openWithSplit` with `preferNewSplit: false`, `allowDuplicate: false` and `focusShownPane: true`, as record opens yield. The sidebar falls back to `selectPipeline` when no other split shows it, or on touch.

## How it was found

Reported while walking pipelines in splits on dev.

## Prevention

`navigation-adapter.test.ts` covers the yield (the clicked split is active when the open is handed over, and focus lands on the split showing the pipeline), the fallback when only the clicked split shows it, and touch. A split showing the pipeline with a record open on top isn't found, because the router claims only the deepest entry; that is shared split-router behavior Shift-click has too.

## Prior art

- [#14374](https://github.com/macro-inc/macro/pull/14374) made record opens from lists and pipelines yield to a split already showing the record (`postmortems/2026/2026-12-06-pr14374-reuse-open-split-when-opening-records-from-lists-and-pipelines.md`); this applies the same yield to the sidebar's pipeline click.
- [#11989](https://github.com/macro-inc/macro/pull/11989) and [#12717](https://github.com/macro-inc/macro/pull/12717): activate the clicked split before routing and move focus to the split you yield to, or the focus tracker hands activation back.
- [#13076](https://github.com/macro-inc/macro/pull/13076): each host's explicit open has to opt into focusing the split it finds.

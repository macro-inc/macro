---
pr: 8216
title: "fix(database): make every table cell clickable across the full row height"
date: 2026-10-18
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: backfilled
---

# fix(database): make every table cell clickable across the full row height

[#8216](https://github.com/macro-inc/macro/pull/8216), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Feedback: in the pipeline table, only part of a cell is clickable. A row grows when one of its cells wraps (multi-select pills, several owners). Every other cell in that row kept its button at one line high, so clicking below the first line did nothing. On a local stack, a row 104px tall left about 57% of each ordinary cell dead.

Before: the lower part of the Owner cell gets no hover and ignores clicks.

[Before](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpipeline-cell-hover-before.png)

After: the whole cell highlights and responds.

[After](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpipeline-cell-hover-after.png)

## Fix

- `database-table.tsx`: the table cell lays out as a grid, so its content stretches to the row height.
- `grid-cell.tsx`: the cell root and the text cell wrappers also lay out as grids, so every cell control (text, reference, select, date, checkbox) fills the cell. Outside the table (record panel, board cards, pipeline cards) the parents have auto height, so nothing changes there.
- In tall rows, values now sit vertically centered, matching the row number column.
- I didn't forward clicks from the empty area to the cell control. Kobalte's dropdown trigger (date cells after first use) opens on `pointerdown`, so a forwarded click would miss it.
- Regression test in the CRM editor harness (`editor.browser.e2e.ts`): forces a tall row and clicks near the bottom of a cell. The shared page setup moved into `beforeEach`.
- Agent guide: `databases.md` notes that the whole cell takes the click.

This touches the shared database table, so regular databases get the same fix.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2203f98f-a979-551d-be64-a6d9b164dce7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/editor.browser.e2e.ts`

## Prior art

_not recorded_

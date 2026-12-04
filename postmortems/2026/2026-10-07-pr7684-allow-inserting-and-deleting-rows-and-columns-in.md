---
pr: 7684
title: "fix(sheets): allow inserting and deleting rows and columns in connected workbooks"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetHeaderMenu.tsx"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(sheets): allow inserting and deleting rows and columns in connected workbooks

[#7684](https://github.com/macro-inc/macro/pull/7684), merged 2026-10-07.

## Symptom

Julia couldn't add rows or columns in "Founder Addresses". The cause wasn't specific to that sheet. `canChangeStructure` / `applyStructure` in the spreadsheet store only allowed structural edits when the source status was `'local'`. Every saved, synced workbook therefore greyed out Insert/Delete in the row and column header menus and showed "Insert and delete are available in local workbooks." The "please have insert/delete columns in non-local workbooks" item in the Sheets feedback doc is the same bug.

Separately, `applyStructure` only saved row growth (`spreadsheetRowAdditions`). An inserted column could push the last column off the sheet's saved width.

## Root cause

_not recorded_

## Fix

- Allow insert/delete when the source is `local` or `connected`. It is still refused while `offline` or `connecting`, so a coordinate shift can't merge long after collaborators kept editing the old coordinates. The menu note now says "Reconnect to insert or delete rows or columns."
- The existing revision check is unchanged: if a collaborator's change arrives while cells are being moved, the insert/delete is cancelled. This matches how range sort already works in shared workbooks.
- Save column growth to `spreadsheetColumnAdditions` alongside rows.
- Updated the spreadsheet README limitation note and `docs/AGENT_GUIDE/documents.md`.

Known limitation, documented in the README: rows and columns still have no stable identities. An edit a collaborator commits to old coordinates after the shift arrives still lands at those coordinates.

## How it was found

_not recorded_

## Prevention

- Store unit tests: a connected workbook moves cells, keeps the inserted column, and undo restores both. `connecting` and `offline` are still refused. `vitest` for `block-spreadsheet`: 61 files, 711 tests passed.
- New live-collaboration Playwright test, using the real sync worker in Miniflare: Alice inserts a row and Bob sees it; Bob inserts a column and Alice sees it. Against the old code, this test fails at the disabled Insert item. The collaboration and spreadsheet browser suites pass (25 tests).
- `just check` and `bun type-check` pass.
- `chart-types` "more chart types" fails in this environment with or without this change.

Before (saved workbook):
[Insert/Delete disabled in a saved workbook](https://cursor.com/agents/bc-b36c2f40-afe3-42e1-8e3a-57b717bf6460/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-fix-shared-row-menu-disabled.png)

After:
[Insert/Delete enabled in a connected workbook](https://cursor.com/agents/bc-b36c2f40-afe3-42e1-8e3a-57b717bf6460/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-shared-row-menu-enabled.png)
[Row and column inserted and synced between two users, 201 rows x 27 columns](https://cursor.com/agents/bc-b36c2f40-afe3-42e1-8e3a-57b717bf6460/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-row-and-column-inserted-live.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-b36c2f40-afe3-42e1-8e3a-57b717bf6460?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-b36c2f40-afe3-42e1-8e3a-57b717bf6460&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

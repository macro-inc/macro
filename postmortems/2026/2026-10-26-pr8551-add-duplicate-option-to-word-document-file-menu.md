---
pr: 8551
title: "fix(block-write): add duplicate option to Word document file menu"
date: 2026-10-26
area: "block-write"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
severity: user-facing
source: backfilled
---

# fix(block-write): add duplicate option to Word document file menu

[#8551](https://github.com/macro-inc/macro/pull/8551), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

The DOCX block (Word documents) was missing the "Duplicate" option in its file menu, while other file types like pptx, fig, psd, spreadsheets, etc. all include it.

## Fix

Added the `{ op: 'copy' }` operation to the DOCX block's file menu, which maps to the "Duplicate" menu item. This brings the Word document file menu in line with other file types.

[Menu screenshot showing file context menu](https://cursor.com/agents/bc-0edad69f-949e-4d31-8ff5-93d54a8423b6/artifacts?path=%2Ftmp%2Fmenu_screenshot.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-0edad69f-949e-4d31-8ff5-93d54a8423b6?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0edad69f-949e-4d31-8ff5-93d54a8423b6&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

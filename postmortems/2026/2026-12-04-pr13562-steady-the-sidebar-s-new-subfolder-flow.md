---
pr: 13562
title: "fix(drive): steady the sidebar's new subfolder flow"
date: 2026-12-04
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/AGENTS.md"
  - "apps/web/src/features/drive-view/browser-test/drive-redesign.browser.e2e.ts"
  - "apps/web/src/features/drive-view/browser-test/drive-redesign.tsx"
  - "apps/web/src/features/drive-view/components/redesign/redesign-folder-tree.tsx"
  - "apps/web/src/features/drive-view/core/folder-tree.test.ts"
  - "apps/web/src/features/drive-view/core/folder-tree.ts"
  - "apps/web/src/features/drive-view/views/mobile/drive-redesign-mobile-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-sidebar.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: written
---

# fix(drive): steady the sidebar's new subfolder flow

[#13562](https://github.com/macro-inc/macro/pull/13562), merged 2026-12-04.

## Symptom

Creating a subfolder from the redesigned Drive sidebar felt unsteady: after
Enter the tree grew a row and then shrank, the hover `+` button moved from
under the pointer when clicked, and its tooltip covered the name field that had
just opened.

## Root cause

The folder tree rendered the new-folder name field and the folder's pending row
as two independent rows. While the write ran, the field stayed mounted
(disabled, showing the name) and the pending row appeared below it, so the same
folder was listed twice until the write returned. Separately, the `+` button
was laid out after an optional disclosure caret: opening the field gave a
childless folder a caret, which shifted the button 24px left. The tooltip used
the default placement, below the button, where the field opens.

## Fix

The name field hides while its write runs and the pending row stands in for
it; a failed write shows the field again with the typed name and focus. A
folder search keeps a folder still being created listed with its ancestors.
The `+` button has one fixed place on every folder row, and its tooltip opens
above it. Desktop and touch sidebars share the change.

## How it was found

User report during review of the redesign, then reproduced on a local stack.

## Prevention

`drive-redesign.browser.e2e.ts` mounts the real sidebar and covers creating a
subfolder, including the single row while the write runs and the failed write;
`core/folder-tree.test.ts` covers the search filter keeping a pending folder.

## Prior art

None found.

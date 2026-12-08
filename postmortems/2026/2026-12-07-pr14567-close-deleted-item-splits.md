---
pr: 14567
title: "fix(drive): close deleted item splits without duplicating lists"
date: 2026-12-07
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/leave-deleted-entry.ts"
  - "apps/web/src/components/app/split-layout/project-back-navigation.ts"
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(drive): close deleted item splits without duplicating lists

[#14567](https://github.com/macro-inc/macro/pull/14567), opened 2026-12-07.

## Symptom

Deleting a document opened in a fresh split beside My Files left two My Files lists. A task deleted from its detail page could remain reachable through browser Back.

## Root cause

Drive deletion popped its detail trail, which opened the list in that split without considering sibling panes or pane history. Tasks deletion pushed the list and retained the deleted task's history entry. Neither callback applied the history cleanup already used for projects.

## Fix

Extract the project deletion navigation unchanged into a shared helper and call it from Drive and Tasks detail deletion callbacks. Return to the previous surviving entry; with no previous entry, close the split if another pane is open or use the owning list fallback. Remove matching entries from open pane histories after navigation settles.

## How it was found

Reproduced on a development build with disposable documents and tasks, using split and inline deletion followed by browser Back.

## Prevention

Real split-router regression tests cover split closure, lone-pane fallback, previous-page restoration, document aliases, other open panes, and browser Back/Forward. Existing project navigation tests guard the behavior-neutral extraction. Parked pane histories, ancestor breadcrumb state, and legacy touch block callbacks retain their existing limitations.

## Prior art

- #14371: Close a deleted project's fresh split instead of duplicating its list; the shared behavior extracted here.
- #13759: Leave a deleted project's page through its navigation owner and capture identifiers before awaiting.
- #13781: Skip removed entries during browser Back.
- #13775: Complete deletion after the server response.
- #322: Remove deleted items from split histories.

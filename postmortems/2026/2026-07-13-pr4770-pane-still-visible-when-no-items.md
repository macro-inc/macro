---
pr: 4770
title: "fix(inbox): pane still visible when no items"
date: 2026-07-13
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/use-preview-pane-visibility.ts"
severity: user-facing
source: enriched
---

# fix(inbox): pane still visible when no items

[#4770](https://github.com/macro-inc/macro/pull/4770), merged 2026-07-13.

## Symptom

The Inbox preview pane could stay visible when the list had no rows.

## Root cause

`usePreviewPaneVisiblity` checked mobile state, split width, and preview state without checking the result count.

## Fix

`use-preview-pane-visibility.ts` reads the list rows from the view. It now requires at least one row before showing the pane.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

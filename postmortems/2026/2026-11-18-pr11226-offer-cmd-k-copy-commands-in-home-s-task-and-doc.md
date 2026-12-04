---
pr: 11226
title: "fix(home): offer Cmd+K copy commands in Home's task and doc previews"
date: 2026-11-18
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): offer Cmd+K copy commands in Home's task and doc previews

[#11226](https://github.com/macro-inc/macro/pull/11226), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A task or Markdown document opened in Home's preview registered no entity commands, so with the cursor in it Cmd+K found no Copy link, Copy ID or Copy branch name (the same item opened on its own page lists them). The preview now registers the same commands the Tasks, Drive and CRM detail headers do, in a hotkey scope of its own under the split's, as Mail's reading pane does: the Home list registers the same command tokens on the split's scope, and a second registration there would replace the list's keys while the preview is open. While the preview has focus, the item's own actions (Mark done, Move, Delete, which closes the preview) apply to the previewed item, as they already do in Home's block previews; with focus on the feed, the list's actions apply to its row as before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 4235
title: "fix(cmd-k): seed typed query into fresh search view"
date: 2026-06-22
area: "cmd-k"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(cmd-k): seed typed query into fresh search view

[#4235](https://github.com/macro-inc/macro/pull/4235), merged 2026-06-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

cmd-k → "Search for X" opened the search view but left the text field empty unless a search split was already open. Opening search into an existing split goes through reattach, which strips `content.params` before the component mounts (added in #4178 so documents don't re-apply a stale initial snapshot on re-navigation) — so `initialQuery` was dropped. Marking only the cmd-k search content `preserveParams: true` keeps its query/filters through that navigation; entry state still wins on back/forward, and #4178's document behavior is untouched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

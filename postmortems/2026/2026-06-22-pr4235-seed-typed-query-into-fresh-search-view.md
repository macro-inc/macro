---
pr: 4235
title: "fix(cmd-k): seed typed query into fresh search view"
date: 2026-06-22
area: "cmd-k"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(cmd-k): seed typed query into fresh search view

[#4235](https://github.com/macro-inc/macro/pull/4235), merged 2026-06-22.

## Symptom

Choosing Search for the typed text from the command palette could open Search with an empty field.

## Root cause

When reattaching content to an existing split, navigation removed `content.params` before the Search component read `initialQuery`.

## Fix

`CommandMenu.tsx` sets `preserveParams` on that Search content. The typed query survives the opening navigation, while back and forward still restore state from the history entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4178](https://github.com/macro-inc/macro/pull/4178): introduced parameter stripping during reattachment to avoid replaying a document snapshot.

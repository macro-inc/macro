---
pr: 2909
title: "fix(dev): local branch name tool"
date: 2026-04-27
area: "dev"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix(dev): local branch name tool

[#2909](https://github.com/macro-inc/macro/pull/2909), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

`gitBranchHmrPlugin` used a Chokidar polling watcher for Git HEAD and had separate event
code for file updates and socket connections.

## Fix

`js/app/packages/app/vite.base.ts` uses Node's `watchFile` and a shared branch update
callback. The plugin unregisters the file watcher when the dev server closes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2793](https://github.com/macro-inc/macro/pull/2793): Also changes how the Vite branch-name plugin reads Git state.

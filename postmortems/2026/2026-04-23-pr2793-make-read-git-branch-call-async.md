---
pr: 2793
title: "fix(vite): make read git branch call async"
date: 2026-04-23
area: "vite"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix(vite): make read git branch call async

[#2793](https://github.com/macro-inc/macro/pull/2793), merged 2026-04-23.

## Symptom

The Vite development server could hang if reading the git branch stalled during a file change.

## Root cause

`gitBranchHmrPlugin` read the branch synchronously before sending the HMR update.

## Fix

`vite.base.ts` adds `readGitBranchAsync` using `exec` and sends the websocket update after the callback resolves. The external command no longer blocks the server's event loop.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

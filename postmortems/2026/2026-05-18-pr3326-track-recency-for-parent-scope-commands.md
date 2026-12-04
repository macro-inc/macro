---
pr: 3326
title: "fix(command): track recency for parent-scope commands"
date: 2026-05-18
area: "command"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(command): track recency for parent-scope commands

[#3326](https://github.com/macro-inc/macro/pull/3326), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Parent-scope commands (e.g. "Change theme") returned early before calling `trackCommandUsage`, so they never showed up in kommand recency. Track them when the nested scope is activated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

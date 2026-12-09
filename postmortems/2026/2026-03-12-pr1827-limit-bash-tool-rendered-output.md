---
pr: 1827
title: "fix: limit bash tool rendered output"
date: 2026-03-12
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/BashCodeExecution.tsx"
severity: user-facing
source: enriched
---

# fix: limit bash tool rendered output

[#1827](https://github.com/macro-inc/macro/pull/1827), merged 2026-03-12.

## Symptom

A long single line of Bash output could appear in full in the AI tool result.

## Root cause

In `BashCodeExecution.tsx`, `CodeFence` checked only the number of lines when deciding whether to truncate output.

## Fix

Apply `MAX_COMMAND_LENGTH` as well as the existing line limit in `CodeFence`. In `BashResult`, check stdout directly when deciding whether output exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

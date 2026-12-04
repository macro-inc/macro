---
pr: 9470
title: "fix(references): open a referencing task as a task"
date: 2026-11-03
area: "references"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/References.test.tsx"
  - "apps/web/src/lib/core/component/References.tsx"
severity: user-facing
source: backfilled
---

# fix(references): open a referencing task as a task

[#9470](https://github.com/macro-inc/macro/pull/9470), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A References row picked its block from the file type alone, so a task that mentions the current item opened in the markdown editor under My Files instead of as a task. The row now resolves its block with `itemToBlockName`, which honors the task subtype (and the snippet and skill subtypes) like other entity-opening paths, and a test covers task and plain document rows.

Macro agent session: https://macro.com/app/agent/1c86b506-a2a7-5e51-9b5b-d228c8628b49

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/References.test.tsx`

## Prior art

_not recorded_

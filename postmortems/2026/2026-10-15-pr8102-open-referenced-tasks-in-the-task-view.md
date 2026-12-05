---
pr: 8102
title: "fix(crm): open referenced tasks in the task view"
date: 2026-10-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/record-tasks-adapter.test.tsx"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): open referenced tasks in the task view

[#8102](https://github.com/macro-inc/macro/pull/8102), merged 2026-10-15.

## Symptom

Tasks opened from a contact or company in CRM landed in the Drive Markdown editor.

## Root cause

The row handler in `record-tasks-adapter.tsx` used an `md` target.

## Fix

Use the `task` target for the same item ID. The task detail view opens through the existing split navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/record-tasks-adapter.test.tsx` covers contact and company tasks and Shift-click.

## Prior art

None found.

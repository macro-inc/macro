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
source: backfilled
---

# fix(crm): open referenced tasks in the task view

[#8102](https://github.com/macro-inc/macro/pull/8102), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

Opening a task from a contact or company's Tasks tab sends it to Drive's markdown editor because the CRM adapter explicitly uses the `md` navigation target. For example, clicking “test olympic bike shop task” on Phil Abernathy's contact opens `/app/drive/md/01a14045-8e72-7433-97e1-92ac19a953d4`.

## Fix

- Use the existing `task` navigation target so these rows open task details, preserving split navigation.
- Add regression coverage for contact, company, and Shift-click navigation.
- Update the CRM browser guide with the expected task-opening behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/record-tasks-adapter.test.tsx`

## Prior art

_not recorded_

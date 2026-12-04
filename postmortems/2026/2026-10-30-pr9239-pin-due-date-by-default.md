---
pr: 9239
title: "fix(tasks): pin due date by default"
date: 2026-10-30
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/constants.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): pin due date by default

[#9239](https://github.com/macro-inc/macro/pull/9239), merged 2026-10-30.

## Symptom

Task due dates did not appear under the title without pinning them manually.

## Root cause

The task defaults in `property/constants.ts` omitted `SYSTEM_PROPERTY_IDS.DUE_DATE`.

## Fix

Add Due Date to the defaults and apply them only when no saved pin list exists. Restore the task composer's missing `isTouchDevice` import for the integration check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

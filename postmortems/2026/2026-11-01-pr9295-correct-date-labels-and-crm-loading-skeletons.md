---
pr: 9295
title: "fix(views): correct date labels and crm loading skeletons"
date: 2026-11-01
area: "views"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/lib/queries/soup/grouped/api.ts"
  - "apps/web/src/lib/queries/soup/grouped/mail-date-groups.ts"
severity: user-facing
source: backfilled
---

# fix(views): correct date labels and crm loading skeletons

[#9295](https://github.com/macro-inc/macro/pull/9295), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Date-grouped views displayed internal snake_case keys instead of readable
section headings. CRM loading placeholders used oversized avatars and dense,
two-line rows that did not match the loaded lists.

## Fix

- Resolve date-group labels and display order through shared bucket metadata.
- Reuse the same metadata for cached Mail grouping.
- Match CRM list placeholders to compact rows with small icons, varied title
  widths, and responsive metadata columns.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

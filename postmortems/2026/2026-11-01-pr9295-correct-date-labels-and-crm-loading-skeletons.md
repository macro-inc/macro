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
source: enriched
---

# fix(views): correct date labels and crm loading skeletons

[#9295](https://github.com/macro-inc/macro/pull/9295), merged 2026-11-01.

## Symptom

Date-grouped lists showed internal keys in headers. CRM loading rows also differed from the loaded compact rows.

## Root cause

Groups did not consistently resolve server keys through display metadata, and the CRM skeleton used large avatars and two-line rows.

## Fix

`lib/queries/soup/grouped/api.ts` shares `DATE_GROUP_BUCKETS` for labels and order, including cached Mail. `features/crm/components/list-state.tsx` uses compact single-line skeleton rows with responsive columns.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

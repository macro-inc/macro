---
pr: 8185
title: "fix(crm): hide inactive record selection checkboxes"
date: 2026-10-16
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-inbox-layout.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): hide inactive record selection checkboxes

[#8185](https://github.com/macro-inc/macro/pull/8185), merged 2026-10-16.

## Symptom

Clicking the visible checkbox on a CRM email row did nothing and blocked opening the email.

## Root cause

The associated record list supplied no selection behavior but still rendered the shared checkbox. The compact email layout ignored `hideCheckbox`.

## Fix

Pass `hideCheckbox` from `record-item-list.tsx` and honor it in `narrow-inbox-layout.tsx`. Keep the row icon visible when the checkbox is hidden.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

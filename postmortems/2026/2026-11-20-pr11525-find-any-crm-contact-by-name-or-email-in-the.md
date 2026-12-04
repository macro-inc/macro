---
pr: 11525
title: "fix(property): find any CRM contact by name or email in the Contacts picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/contact-suggestions.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
severity: user-facing
source: backfilled
---

# fix(property): find any CRM contact by name or email in the Contacts picker

[#11525](https://github.com/macro-inc/macro/pull/11525), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A task's Contacts property picker (side panel, Contacts > Add) answered "No contacts found" for contacts that Customers > People lists, typed by name or by email. The picker read only Quick Access, which holds the 500 most recently updated contacts plus whatever the local cache has backfilled; contacts reach the cache in the last of the serial backfill lanes, so in a busy account an older contact is in neither. On dev, a team with about 7.5k visible contacts showed the empty state for a contact that was the ~1,500th most recently updated, while Customers > People found it.

## Fix

A typed search in a picker that allows contacts also reads the server's CRM contact search, the same `useCrmContactsQuery` source @ mentions and Cmd+K use. Its rows join the Quick Access rows, one row per email, and the picker's existing ranking and paging apply to both.

```
typed text ──┬─ Quick Access (recent + cached contacts)  ─┐
             └─ 250 ms ─ server CRM contact search ───────┴─ one row per email ─ picker ranking
empty text ──── Quick Access recents only (unchanged)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx`

## Prior art

_not recorded_

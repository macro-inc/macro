---
pr: 11563
title: "fix(crm): focus an already open record from a list row's reference pill"
date: 2026-11-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/extractors-property/entity-reference-properties.test.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-reference-properties.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): focus an already open record from a list row's reference pill

[#11563](https://github.com/macro-inc/macro/pull/11563), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

On Customers activity rows, an item shows its Companies and Contacts as pills, with the rest behind **+N**. When the record a pill points to was already open in another split, clicking the pill, shift-clicking it, or picking the record from **+N** brought that split forward and then lost it again: the list's split ended up active, so the click appeared to do nothing.

The cause is focus. The press moved focus to the pill, and a closing **+N** menu hands focus back to its control. The split layout makes the split that last took focus the active one a moment later, which undid the navigation.

## Fix

- A pill takes its click through `useSplitNavigationHandler`, as mention links, collection chips and the property link pills do, so the press leaves focus where it was.
- The **+N** control lets go of the focus its closing menu hands back once a menu row has opened a record, and focus goes to the split the record opened in. Dismissing the menu without picking still returns focus to the control.
- A **+N** row opens in a new split on Shift, as a pill does. It ignored Shift before.
- Tests: `entity-reference-properties.test.tsx` covers a pill (plain and Shift), a dismissed menu, a picked menu row and Shift picks by pointer and keyboard. The pill and the pick cases fail on main; the dismissed-menu case guards keyboard focus.
- Docs: the entity README and the CRM agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-property/entity-reference-properties.test.tsx`

## Prior art

_not recorded_

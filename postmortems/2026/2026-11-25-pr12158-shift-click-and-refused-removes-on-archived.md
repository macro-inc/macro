---
pr: 12158
title: "fix(crm): shift-click and refused removes on archived blacklist rows"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/email-privacy.test.ts"
  - "apps/web/src/features/crm/queries/email-privacy.ts"
  - "apps/web/src/features/crm/views/email-privacy.test.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): shift-click and refused removes on archived blacklist rows

[#12158](https://github.com/macro-inc/macro/pull/12158), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two follow-ups to the archived-company rows on the CRM team blacklist.

**Open company and shift-click.** The button ignored shift, so shift-click replaced the current split instead of opening the company beside it. It now uses `useSplitNavigationHandler` with `preferNewSplit: event.shiftKey`, the same as the contact panel's company link. The press no longer moves focus, so the split it opens or reuses stays active. When the company is already open in another split, both click and shift-click focus that split, as before. Touch layouts ignore `preferNewSplit`, as they do everywhere.

**A refused remove now refreshes the list.** If the list was read before the company was archived, the server refuses Remove with a 409, and the toast already says to restore the company. The row kept offering Remove until the page was reloaded. That refusal now invalidates the privacy settings, so the row becomes the archived one with **Open company**.

Each change has a unit test that fails on main: the view test covers click, shift-click and focus, and the query test covers the reread after the 409. I walked both on a local stack at 1440 and 390.

Local stack, synthetic data, after this change:

| Shift-click from Settings → CRM (new split) | Dialog, company already open beside it |
| --- | --- |
|  |  |

| Refused remove at 1440: row rereads | Same at 390 |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/queries/email-privacy.test.ts`
- `apps/web/src/features/crm/views/email-privacy.test.tsx`

## Prior art

_not recorded_

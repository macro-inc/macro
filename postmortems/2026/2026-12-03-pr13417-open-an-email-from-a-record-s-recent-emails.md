---
pr: 13417
title: "fix(crm): open an email from a record's Recent emails"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(crm): open an email from a record's Recent emails

[#13417](https://github.com/macro-inc/macro/pull/13417), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

On desktop, clicking an email thread under **Recent emails** on a company or person page did nothing; the console logged `Split router could not resolve navigation target`. An item opened from a record goes to the route for the section it was opened from. From the Overview that is the Files/Overview item route, whose params accepted only documents, so an email target never resolved. Shift-click worked (it opens through the generic split navigation), and phones were unaffected (they show records outside the Customers workspace route).

## Fix

`crmRecordFileItemParams` (`features/crm/crm-route.ts`) now takes the same item types as the other item routes (document, email, call) instead of only documents. `itemDestination` already sends Overview items to this route, so an email opened from the Overview lands at `/<company-or-contact>/<id>/email/<thread-id>` and keeps the Overview as its section. Its claim (`email:<id>`) matches the Mail route's, so the router finds a split already showing the thread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/crm-route.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`

## Prior art

_not recorded_

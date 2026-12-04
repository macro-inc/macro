---
pr: 11887
title: "fix(crm): keep Add email beside a contact's addresses"
date: 2026-11-23
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/host-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): keep Add email beside a contact's addresses

[#11887](https://github.com/macro-inc/macro/pull/11887), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Once a contact has an address, Add email follows the property panel's add-value button: a 24px ghost icon button in extra-muted ink, named and tooltipped Add email, with the CRM's 12px glyph (as Go to company uses). The addresses now wrap among themselves, so the button ends their last line instead of floating between the email and company in the header or dropping onto a line of its own in Record details, and a long address truncates there instead of running past the panel. Add, make primary, remove and focus return behave as before; the button now shows the address pills' focus ring.

Unrelated work included: the CRM archive browser fixture stopped building when CRM and Soup modules gained imports its stand-ins lacked, so the first commit adds them. Its company-relation tests are stale against main and fail there too; they are left for a separate change.

| | Before | After |
| --- | --- | --- |
| Desktop, one address |  |  |
| Desktop, three addresses |  |  |
| Phone header |  |  |
| Phone Record details |  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/entity-preview.tsx`
- `apps/web/src/features/crm/browser-test/archive/host-preview.tsx`
- `apps/web/src/features/crm/browser-test/archive/preview-adapters.ts`

## Prior art

_not recorded_

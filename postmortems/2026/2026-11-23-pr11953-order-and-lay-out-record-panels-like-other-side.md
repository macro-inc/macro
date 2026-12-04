---
pr: 11953
title: "fix(crm): order and lay out record panels like other side panels"
date: 2026-11-23
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/company-list-membership.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-details-section.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): order and lay out record panels like other side panels

[#11953](https://github.com/macro-inc/macro/pull/11953), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

The contact and company information panels (Show details on desktop, the details sheet on a phone) did not look like the app's other side panels:

- They listed References right after Record details, while every other side panel shows Properties before References.
- Record details rendered at the section body's larger text size in full ink, so its Name, Email, Company and Website rows were bigger and darker than the section titles and the Properties rows under them.
- The References empty state carried its own padding on top of the section's, so it sat indented from everything else.

## Fix

One order constant, `RECORD_PANEL_ORDER` in `core/record.ts`, now places both panels' sections:

```
before                          after
Record details   10             Record details   10
References       20             Properties       20
Properties       30             Lists            30  (company)
Lists            40 (company)   Email sharing    40  (company)
Email sharing    50 (company)   References       50
```

Record details moves from `EntityMetadataRow` onto the side panel's own label/value grid (`SidePanel.Grid` / `SidePanel.Row`), the same grid `EntityPropertiesSection` uses. Its labels become the small muted labels of the Properties rows and its values take the 12px body size. The editable email and company pills keep their own controls and sizing.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/fixture.tsx`
- `apps/web/src/features/crm/browser-test/archive/preview-adapters.ts`
- `apps/web/src/features/crm/views/record-detail.test.tsx`

## Prior art

_not recorded_

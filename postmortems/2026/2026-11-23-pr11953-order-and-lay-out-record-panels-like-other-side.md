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
source: enriched
---

# fix(crm): order and lay out record panels like other side panels

[#11953](https://github.com/macro-inc/macro/pull/11953), merged 2026-11-23.

## Symptom

Contact and company details placed References before Properties and used larger, darker record detail rows. The References empty state was additionally indented.

## Root cause

The record panels specified their own section order and row layout, and the empty state nested its own padding inside the section.

## Fix

Use `RECORD_PANEL_ORDER` in `core/record.ts` and lay out both record detail panels with the shared `SidePanel` grid and rows. Remove the extra empty-state padding.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts` for the record panel.

## Prior art

None found.

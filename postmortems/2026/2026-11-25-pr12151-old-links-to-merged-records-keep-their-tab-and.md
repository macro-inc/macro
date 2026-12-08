---
pr: 12151
title: "fix(crm): old links to merged records keep their tab and message"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-company/definition.ts"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/definition.ts"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/ParamsProvider.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/internal/open-tracker.test.ts"
  - "apps/web/src/lib/core/internal/open-tracker.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): old links to merged records keep their tab and message

[#12151](https://github.com/macro-inc/macro/pull/12151), merged 2026-11-25.

## Symptom

Old links to merged CRM records lost their selected tab or Discussion message. On phones they could also trigger repeated unauthorized history requests.

## Root cause

Redirects carried only the survivor's type and ID, and `BlockLoader` recorded the visit under the old route ID before resolving the record.

## Fix

CRM routes and record block adapters carry the source section and message target into the survivor. `openHistoryFromView` lets the record view log the visit with its resolved ID.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/route-adapter.test.tsx`, `views/record-detail.test.tsx`, both CRM block adapter tests, `apps/web/src/lib/core/internal/BlockLoader.test.tsx`, and `open-tracker.test.ts` cover routing and history.

## Prior art

- [#12145](https://github.com/macro-inc/macro/pull/12145): Added redirects from merged contact links to the surviving contact.

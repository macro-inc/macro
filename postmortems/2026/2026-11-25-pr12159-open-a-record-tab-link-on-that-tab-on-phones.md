---
pr: 12159
title: "fix(crm): open a record tab link on that tab on phones"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): open a record tab link on that tab on phones

[#12159](https://github.com/macro-inc/macro/pull/12159), merged 2026-11-25.

## Symptom

Customer links to specific company or contact sections opened Overview on touch.

## Root cause

The touch redirect in `app-middleware.ts` discarded the section from the original route.

## Fix

The redirect carries the section in the standalone record URL. Both record adapters use `createRecordSection` to apply it once, then remove it from the URL and persist later changes in history.

## How it was found

_not recorded_

## Prevention

`crm-route.test.ts`, `CompanyBlockAdapter.test.tsx`, and `ContactBlockAdapter.test.tsx` cover the redirect and record section handling.

## Prior art

- [#12151](https://github.com/macro-inc/macro/pull/12151): Earlier work preserving destination tabs for merged-record links.

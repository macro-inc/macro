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
source: enriched
---

# fix(crm): open an email from a record's Recent emails

[#13417](https://github.com/macro-inc/macro/pull/13417), merged 2026-12-03.

## Symptom

On desktop, clicking Recent emails on a company or person record could do nothing and report an unresolved navigation target.

## Root cause

The CRM Files and Overview item route in `crm-route.ts` accepted only document IDs and metadata, so it could not resolve a thread opened from Overview.

## Fix

Allow supported item types on the scoped Files and Overview route while retaining document metadata for documents. Open threads over their originating record section.

## How it was found

_not recorded_

## Prevention

`crm/crm-route.test.ts` and `crm/route-adapter.test.tsx` cover thread resolution on the record route.

## Prior art

- [#8344](https://github.com/macro-inc/macro/pull/8344): Established scoped URLs for CRM records and pipelines.
- [#9298](https://github.com/macro-inc/macro/pull/9298): Kept linked item navigation within Customers.

---
pr: 9613
title: "fix(crm): load contact files without an email address"
date: 2026-11-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/queries/record-items.test.ts"
  - "apps/web/src/features/crm/queries/record-items.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): load contact files without an email address

[#9613](https://github.com/macro-inc/macro/pull/9613), merged 2026-11-04.

## Symptom

Opening Files for a CRM contact without an email returned HTTP 422.

## Root cause

`record-items.ts` sent a null email-attachment participant, which the API could not deserialize.

## Fix

The record items query only adds the attachment participant filter for a contact with an address. It still scopes results by CRM association and excludes tasks.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/queries/record-items.test.ts` covers missing, null, and empty addresses and companies without domains.

## Prior art

None found.

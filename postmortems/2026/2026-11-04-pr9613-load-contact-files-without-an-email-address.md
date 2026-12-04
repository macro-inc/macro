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
source: backfilled
---

# fix(crm): load contact files without an email address

[#9613](https://github.com/macro-inc/macro/pull/9613), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Opening Files for a contact without an email sends a null email-attachment
participant and fails API deserialization with HTTP 422.

## Fix

- Add the email-attachment participant filter only when the contact has an
  address, preserving CRM association scope and task exclusion.
- Cover null, omitted, and empty contact emails and companies without domains.
- Document Files behavior for contacts without an email.

[Desktop and phone before/after](https://gab-dev.tail90e751.ts.net/crm-contact-files-20261104/)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/queries/record-items.test.ts`

## Prior art

_not recorded_

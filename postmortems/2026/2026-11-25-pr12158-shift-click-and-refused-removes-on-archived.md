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
source: enriched
---

# fix(crm): shift-click and refused removes on archived blacklist rows

[#12158](https://github.com/macro-inc/macro/pull/12158), merged 2026-11-25.

## Symptom

Shift-clicking an archived company in the CRM blacklist could replace the current split, and a refused Remove could leave stale row actions.

## Root cause

The navigation handler ignored Shift, and the mutation's 409 path did not refresh the list.

## Fix

`email-privacy.tsx` uses `useSplitNavigationHandler` with the Shift preference. The email privacy query refreshes the list after an archive-related refusal.

## How it was found

_not recorded_

## Prevention

`crm/queries/email-privacy.test.ts` covers rereading after refusal, and `crm/views/email-privacy.test.tsx` covers navigation.

## Prior art

- [#12144](https://github.com/macro-inc/macro/pull/12144): Added links from archived blacklist domains to companies.

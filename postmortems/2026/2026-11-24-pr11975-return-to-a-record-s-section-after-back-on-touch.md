---
pr: 11975
title: "fix(crm): return to a record's section after Back on touch"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
severity: user-facing
source: enriched
---

# fix(crm): return to a record's section after Back on touch

[#11975](https://github.com/macro-inc/macro/pull/11975), merged 2026-11-24.

## Symptom

On touch devices, returning from a file opened in a CRM record's Files section landed on Overview.

## Root cause

The company and contact block adapters kept the selected section in a local signal that reset on remount.

## Fix

Both adapters use `useEntryState` to store the section in split history. The state is keyed by record type and ID so records in one preview host retain independent sections.

## How it was found

_not recorded_

## Prevention

`CompanyBlockAdapter.test.tsx` and `ContactBlockAdapter.test.tsx` cover restoring the section.

## Prior art

None found.

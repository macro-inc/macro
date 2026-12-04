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
source: backfilled
---

# fix(crm): return to a record's section after Back on touch

[#11975](https://github.com/macro-inc/macro/pull/11975), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone or tablet, Back from a file opened in a company's or contact's Files section landed on Overview, because the standalone record view kept its section in a signal that restarted at Overview on remount. The company and contact block adapters now keep the section in their split history entry with `useEntryState`, which saves it before navigating away and restores it on Back. The key includes the record's type and id because preview hosts such as the notifications inbox show many records in one entry; each still starts on its own Overview, and a fresh open does too.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`

## Prior art

_not recorded_

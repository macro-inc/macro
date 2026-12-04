---
pr: 508
title: "Fix: Contact names not reactive to display name fetch"
date: 2025-12-08
area: "repo"
crates: []
paths:
  - "js/app/packages/core/user/contactService.ts"
  - "js/app/packages/core/user/displayName.ts"
severity: user-facing
source: backfilled
---

# Fix: Contact names not reactive to display name fetch

[#508](https://github.com/macro-inc/macro/pull/508), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The data transformation in `getContacts` was not reactive to changes made to the `userDisplayNames` because reading after an `await` call breaks reactivity. This changes the data transformation for contacts to happen in `useContacts` instead which fixes the issue.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

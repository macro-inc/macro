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
source: enriched
---

# Fix: Contact names not reactive to display name fetch

[#508](https://github.com/macro-inc/macro/pull/508), merged 2025-12-08.

## Symptom

Contact names did not refresh in the UI after display names were fetched.

## Root cause

In `contactService.ts`, `getContacts` called `idToDisplayName` after an `await`, outside Solid's reactive tracking.

## Fix

Return contact IDs from `getContacts` and map them to contact records in the `useContacts` memo. The memo now tracks reads through `idToDisplayName` and reruns when the name store changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

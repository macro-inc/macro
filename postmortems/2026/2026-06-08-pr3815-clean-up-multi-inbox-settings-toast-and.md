---
pr: 3815
title: "fix: clean up multi-inbox settings toast and optimistic add/remove"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/email-link/index.ts"
  - "js/app/packages/queries/email/link.ts"
severity: user-facing
source: backfilled
---

# fix: clean up multi-inbox settings toast and optimistic add/remove

[#3815](https://github.com/macro-inc/macro/pull/3815), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shortens the inbox-removal toast to "Inbox removed" and makes the inbox settings panel optimistic: removals drop the row immediately and roll back (with the existing error toast) on failure, and the add flow primes the links cache on OAuth return so the new inbox shows without waiting for a refetch.

Leaves the FA IdP unlink path untouched (handled in the sibling remove_link task).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix: clean up multi-inbox settings toast and optimistic add/remove

[#3815](https://github.com/macro-inc/macro/pull/3815), merged 2026-06-08.

## Symptom

Linked inbox changes in Account settings took time to appear after removal or returning from authorization.

## Root cause

Removal lacked an optimistic links-cache update, and `EmailAuth` navigated away without refreshing the links cache.

## Fix

`queries/email/link.ts` adds a removal mutation that removes the row immediately and restores it on failure. `EmailAuth.tsx` awaits a links refetch before navigating back, and `Account.tsx` shortens the removal confirmation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

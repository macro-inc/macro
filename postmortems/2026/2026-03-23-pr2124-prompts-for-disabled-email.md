---
pr: 2124
title: "fix(fe): Prompts for disabled email"
date: 2026-03-23
area: "fe"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/core/component/EmailPermissionsBanner.tsx"
severity: user-facing
source: enriched
---

# fix(fe): Prompts for disabled email

[#2124](https://github.com/macro-inc/macro/pull/2124), merged 2026-03-23.

## Symptom

After signing in without email permissions, users lacked a re-authentication prompt in Mail or Compose.

## Root cause

The account settings offered a separate Enable flow, and the mail and compose views did not explain the missing link.

## Fix

`SoupView` and the compose view render `EmailPermissionsBanner` for the missing-permissions case. Account settings show a disabled status with an explanation, and the auth callback prompts users to select email permissions at sign-in.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

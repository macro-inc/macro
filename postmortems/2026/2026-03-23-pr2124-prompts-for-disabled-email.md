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
source: backfilled
---

# fix(fe): Prompts for disabled email

[#2124](https://github.com/macro-inc/macro/pull/2124), merged 2026-03-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- When a user has not granted email permissions during Google OAuth sign-in, show an informative banner in the Soup mail view and the email Compose view explaining they need to re-authenticate with email permissions enabled, with a Logout button
- Update the Settings Account page to show Disabled with a (?) tooltip explaining the missing permissions, instead of the old Enable button that triggered a separate OAuth flow
- Replace DeprecatedTextButton with the Button component from @ui/components/Button in the new banners

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

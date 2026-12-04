---
pr: 2326
title: "fix: call initEmailLink on login flow"
date: 2026-04-01
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
severity: user-facing
source: backfilled
---

# fix: call initEmailLink on login flow

[#2326](https://github.com/macro-inc/macro/pull/2326), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The email-service `/init` endpoint was called during the signup flow (`PostSignupRedirect` and `EmailSignupCallback`) but was missing from all login paths. This meant users logging in via the standard login flow would not have their email service initialized.

**Changes:**
- **Login.tsx**: Added `PostLoginRedirect` component (mirrors signup's `PostSignupRedirect`) that calls `initEmailLink()` before navigating to `/`. Also added the call to the email/passwordless `onComplete` handler and the session token login path.
- **LoginOptions.tsx**: Added `initEmailLink()` to the iOS native SSO login path after `invalidateAllAfterLogin()`.

All paths silently ignore `AlreadyInitialized` errors, matching the existing signup behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

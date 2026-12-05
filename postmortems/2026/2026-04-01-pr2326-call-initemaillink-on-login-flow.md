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
source: enriched
---

# fix: call initEmailLink on login flow

[#2326](https://github.com/macro-inc/macro/pull/2326), merged 2026-04-01.

## Symptom

Users who logged in could reach the app without the email service being initialized.

## Root cause

Signup invoked the email service's `/init` endpoint, but the login callbacks and
redirects omitted `initEmailLink`.

## Fix

`js/app/packages/app/component/auth/Login.tsx` initializes email on the redirect,
session-token, and passwordless paths. `LoginOptions.tsx` does the same after
invalidating cached state on native iOS SSO. All paths suppress the already-initialized
error.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2107](https://github.com/macro-inc/macro/pull/2107): Also changes the post-login invalidation sequence used by these paths.

---
pr: 4109
title: "fix(email): stop double email init on login"
date: 2026-06-16
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginNew.tsx"
severity: user-facing
source: enriched
---

# fix(email): stop double email init on login

[#4109](https://github.com/macro-inc/macro/pull/4109), merged 2026-06-16.

## Symptom

Login sent two email initialization requests and could start duplicate backfills.

## Root cause

The login-method handlers called `initEmailLink`, and `PostLoginRedirect` called it again on mount.

## Fix

`Login.tsx` and `LoginNew.tsx` remove the initialization from the redirect. The per-method handlers continue to own email initialization.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

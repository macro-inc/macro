---
pr: 392
title: "fix(email): need to call init always to set link"
date: 2025-12-01
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/core/email-link/index.ts"
severity: user-facing
source: backfilled
---

# fix(email): need to call init always to set link

[#392](https://github.com/macro-inc/macro/pull/392), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This was my mistake. I made an incorrect assumption when refactoring email linking logic. I was assuming that email links got created during sso login in both fusion auth and email service, but it turns out `emailClient.init` creates the link in email_service.
This pr changes it so on connect & on signup we try to call `emailClient.init` and properly check the error for a `400` if it already exists to not panic.


Unrelated: seems like error codes aren't being properly propogated from email client rn.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

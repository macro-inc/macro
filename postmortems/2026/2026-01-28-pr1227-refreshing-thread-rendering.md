---
pr: 1227
title: "fix(email): Refreshing thread rendering"
date: 2026-01-28
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/MacroSignatureButton.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Refreshing thread rendering

[#1227](https://github.com/macro-inc/macro/pull/1227), merged 2026-01-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixing issue where we would display an email thread before resolving if a user is a paid user or not, resulting in the `Sent With Macro` signature appearing for a split second in the compose box. Fixing a similar issue with the emails themselves where it would show `Sender to Evan` for a split second before showing `Sender to Me` in the EmailTopBar because we were displaying the email before resolving the user context.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

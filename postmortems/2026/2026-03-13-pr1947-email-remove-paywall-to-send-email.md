---
pr: 1947
title: "fix[email]: remove paywall to send email"
date: 2026-03-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/Compose.tsx"
severity: user-facing
source: enriched
---

# fix[email]: remove paywall to send email

[#1947](https://github.com/macro-inc/macro/pull/1947), merged 2026-03-13.

## Symptom

The email composer displayed an upgrade prompt when a user without paid access tried to send email.

## Root cause

`EmailCompose` branched on `hasPaidAccess()` in its footer.

## Fix

Remove the paid-access branch and paywall dependency from `block-email/component/Compose.tsx`. Retain the prompt for an unconnected email account.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

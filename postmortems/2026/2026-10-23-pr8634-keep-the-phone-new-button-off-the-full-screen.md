---
pr: 8634
title: "fix(email): keep the phone New button off the full-screen composer"
date: 2026-10-23
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(email): keep the phone New button off the full-screen composer

[#8634](https://github.com/macro-inc/macro/pull/8634), merged 2026-10-23.

## Symptom

On touch devices, the floating New button appeared over the full-screen email composer
when the message body was unfocused.

## Root cause

The composer left the bottom accessory slot available to the page's floating New
control.

## Fix

`apps/web/src/features/email-compose/views/email-compose.tsx` occupies the bottom
accessory slot with empty content while the full-screen composer is open. New returns
when the composer closes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/views/email-compose.test.tsx` covers suppression of
the New button during full-screen compose.

## Prior art

None found.

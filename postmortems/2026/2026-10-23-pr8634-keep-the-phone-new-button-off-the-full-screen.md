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
source: backfilled
---

# fix(email): keep the phone New button off the full-screen composer

[#8634](https://github.com/macro-inc/macro/pull/8634), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone or tablet, Forward by email from a calendar event, or any new email, opens the composer full screen. The page's floating New button stayed on top of it whenever the message body wasn't focused. The composer now holds the bottom accessory slot empty, as full-screen management screens already do, so New steps aside while it's open and returns when you go back. Desktop is unchanged, because float regions only exist on touch devices.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/views/email-compose.test.tsx`

## Prior art

_not recorded_

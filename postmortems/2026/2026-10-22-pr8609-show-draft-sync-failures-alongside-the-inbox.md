---
pr: 8609
title: "fix(email-compose): show draft sync failures alongside the inbox banner"
date: 2026-10-22
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
severity: user-facing
source: enriched
---

# fix(email-compose): show draft sync failures alongside the inbox banner

[#8609](https://github.com/macro-inc/macro/pull/8609), merged 2026-10-22.

## Symptom

A failed draft sync could lose its message and Retry action when the compose view also lacked a connected inbox.

## Root cause

`LoadedEmailComposeView` put sync status in the alternate branch of the missing-inbox banner.

## Fix

`email-compose.tsx` renders the banner and sync status independently in the same notice slot. Both can appear when applicable.

## How it was found

Review of the earlier composer change identified the conflicting branches.

## Prevention

`apps/web/src/features/email-compose/views/email-compose.test.tsx` checks the combined missing-inbox and failed-sync state.

## Prior art

- [#8606](https://github.com/macro-inc/macro/pull/8606): moved draft sync status into the composer notice slot.

---
pr: 707
title: "fix(email): Add horizontal padding for compose for small containers"
date: 2025-12-18
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Compose.tsx"
severity: user-facing
source: enriched
---

# fix(email): Add horizontal padding for compose for small containers

[#707](https://github.com/macro-inc/macro/pull/707), merged 2025-12-18.

## Symptom

The email composer lacked horizontal padding on narrow screens.

## Root cause

`EmailCompose` used a full-width wrapper without horizontal padding.

## Fix

`js/app/packages/block-email/component/Compose.tsx` adds `px-4` to the message-width
wrapper. This gives the composer side gutters at narrow widths.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

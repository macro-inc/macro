---
pr: 3542
title: "fix(sidebar): promo showing for paid users"
date: 2026-05-26
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): promo showing for paid users

[#3542](https://github.com/macro-inc/macro/pull/3542), merged 2026-05-26.

## Symptom

Paid users could still see upgrade promotions in the app sidebar.

## Root cause

The promotion conditions in `AppSidebar` did not check whether the account already had
paid access.

## Fix

`js/app/packages/app/component/app-sidebar/sidebar.tsx` adds `useHasPaidAccess` and
gates both promotion placements on its value. Paid access suppresses those placements.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

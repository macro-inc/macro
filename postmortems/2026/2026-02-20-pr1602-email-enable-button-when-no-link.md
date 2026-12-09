---
pr: 1602
title: "fix(settings): Email enable button when no link"
date: 2026-02-20
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
severity: user-facing
source: enriched
---

# fix(settings): Email enable button when no link

[#1602](https://github.com/macro-inc/macro/pull/1602), merged 2026-02-20.

## Symptom

In production, Account settings showed Disable for a user without a linked email account.

## Root cause

`Account.tsx` required `DEV_MODE_ENV` as well as an inactive email connection before it would render Enable.

## Fix

The Enable branch now depends only on `!emailActive()`. An unlinked account sees Enable in production.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

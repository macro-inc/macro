---
pr: 4589
title: "fix(email): mount add-inbox dialog at app root"
date: 2026-07-08
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/AddInboxDialog.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/settings/Email.tsx"
severity: user-facing
source: backfilled
---

# fix(email): mount add-inbox dialog at app root

[#4589](https://github.com/macro-inc/macro/pull/4589), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Moves the add-inbox confirmation dialog from inside `EmailCard` to the `Layout` app root, gated on its open signal, so it opens immediately instead of waiting for the settings Connected surface to mount through Suspense.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

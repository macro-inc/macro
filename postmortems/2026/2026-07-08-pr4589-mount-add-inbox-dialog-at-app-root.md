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
source: enriched
---

# fix(email): mount add-inbox dialog at app root

[#4589](https://github.com/macro-inc/macro/pull/4589), merged 2026-07-08.

## Symptom

The Add Inbox confirmation did not appear until the Connected settings view finished loading.

## Root cause

The dialog was mounted under `EmailCard` in `settings/Email.tsx`, which could be held by Suspense.

## Fix

Export the dialog's open signal from `AddInboxDialog.tsx` and use it to mount the dialog in `Layout.tsx`. Remove the nested instance so opening the confirmation no longer depends on Settings initialization.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

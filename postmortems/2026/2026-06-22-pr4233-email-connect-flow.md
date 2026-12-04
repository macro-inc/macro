---
pr: 4233
title: "fix: email connect flow"
date: 2026-06-22
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
  - "js/app/packages/app/component/settings/Email.tsx"
  - "js/app/packages/core/email-link/index.ts"
severity: user-facing
source: backfilled
---

# fix: email connect flow

[#4233](https://github.com/macro-inc/macro/pull/4233), merged 2026-06-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Prefers `useAddInboxFlow` for all email connection, which correctly handles native tauri auth plugin. Also fixes issue with desktop connect for users who did not give email permissions on initial login.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

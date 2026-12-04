---
pr: 808
title: "fix(email): Email draft not displaying when moving between soup and email"
date: 2026-01-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Email draft not displaying when moving between soup and email

[#808](https://github.com/macro-inc/macro/pull/808), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When drafts were saved or deleted, the email thread messages were not updated so when you came back, it would display stale data. This PR updates it to refetch the thread messages after saving or deleting a draft occurs

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

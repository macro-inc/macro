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
source: enriched
---

# fix: email connect flow

[#4233](https://github.com/macro-inc/macro/pull/4233), merged 2026-06-22.

## Symptom

Desktop users who skipped email permissions at initial login could have trouble connecting an inbox later.

## Root cause

The Soup empty state and Email settings called the older `useEmailLinks` popup flow, bypassing the native auth handling in `useAddInboxFlow`.

## Fix

Route both entry points through `useAddInboxFlow` and remove the old connect helper from `core/email-link/index.ts`. Clear the settings pending state in a `finally` block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

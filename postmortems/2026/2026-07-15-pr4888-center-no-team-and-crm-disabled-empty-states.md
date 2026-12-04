---
pr: 4888
title: "fix(crm): center no-team and CRM-disabled empty states"
date: 2026-07-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
severity: user-facing
source: enriched
---

# fix(crm): center no-team and CRM-disabled empty states

[#4888](https://github.com/macro-inc/macro/pull/4888), merged 2026-07-15.

## Symptom

The CRM setup prompts for users without a team or with CRM disabled appeared left-aligned.

## Root cause

The two setup branches in `empty-states.tsx` used the default `EmptyStatePanel` layout used for list data.

## Fix

Both setup branches pass the `centered` option. Their calls to action now use the centered panel layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 11709
title: "fix(crm): list everyone in Who can use CRM when agent teammates are refused"
date: 2026-11-21
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/primitives/team-roster.ts"
  - "apps/web/src/features/settings/views/crm-member-access.test.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): list everyone in Who can use CRM when agent teammates are refused

[#11709](https://github.com/macro-inc/macro/pull/11709), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Who can use CRM waited for the agent teammates read before listing people, and showed a retry row when that read failed. The server refuses it (403) while the agent teammates rollout is off for the viewer, so for those admins the list never appeared. A refused read (403 or 401) now means there are no agents to tell apart, as Members already treats it, and the list shows everyone; only other failures (network, server errors) offer Try again.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/views/crm-member-access.test.tsx`

## Prior art

_not recorded_

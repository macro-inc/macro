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
source: enriched
---

# fix(crm): list everyone in Who can use CRM when agent teammates are refused

[#11709](https://github.com/macro-inc/macro/pull/11709), merged 2026-11-21.

## Symptom

When the agent teammate rollout was off, some admins saw Try again instead of the CRM access roster.

## Root cause

The roster treated a denied agent teammate lookup as a first-load failure, even though the viewer could still list team members.

## Fix

In `team-roster.ts`, treat 401 and 403 as an empty agent list. Keep the retry state for other failures.

## How it was found

_not recorded_

## Prevention

Updated `settings/views/crm-member-access.test.tsx`.

## Prior art

None found.

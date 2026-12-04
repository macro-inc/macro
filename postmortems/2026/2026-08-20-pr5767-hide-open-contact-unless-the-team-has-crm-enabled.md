---
pr: 5767
title: "fix(crm): hide Open contact unless the team has CRM enabled"
date: 2026-08-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
severity: user-facing
source: enriched
---

# fix(crm): hide Open contact unless the team has CRM enabled

[#5767](https://github.com/macro-inc/macro/pull/5767), merged 2026-08-20.

## Symptom

A user could see Open contact in a hover card even when their team had CRM disabled.

## Root cause

`UserTooltip` did not also require CRM enablement for the current team.

## Fix

`UserTooltip.tsx` gates the action on the feature flag and `team.crm_enabled`. A local Suspense boundary limits the team-query wait to that action.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/UserTooltip.test.tsx` covers a disabled flag, disabled team CRM, and no team.

## Prior art

None found.

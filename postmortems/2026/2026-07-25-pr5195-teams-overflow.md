---
pr: 5195
title: "fix(onboarding): teams overflow"
date: 2026-07-25
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/setup/flow/TeamStep.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): teams overflow

[#5195](https://github.com/macro-inc/macro/pull/5195), merged 2026-07-25.

## Symptom

Adding several invite fields could overflow the team setup form.

## Root cause

`CreateTeamForm` rendered the invitation fields without a bounded scroll container.

## Fix

Wrap the invite fields in a scrollable list in `TeamStep.tsx`. Adding a field scrolls the list to its bottom after the new field renders.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

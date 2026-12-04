---
pr: 10763
title: "fix(marketing): restore hero signup and balance toolbar spacing"
date: 2026-11-13
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/marketing/components/homepage-crm.css"
  - "apps/marketing/src/features/marketing/components/homepage/MacroHero.tsx"
  - "docs/agent-guide/README.md"
severity: user-facing
source: enriched
---

# fix(marketing): restore hero signup and balance toolbar spacing

[#10763](https://github.com/macro-inc/macro/pull/10763), merged 2026-11-13.

## Symptom

The homepage hero signup action could change the URL but leave an empty marketing shell. The CRM demo toolbar also had uneven vertical spacing.

## Root cause

The marketing router intercepted the app signup link, and the CRM panel added an extra top inset.

## Fix

Force document navigation from `MacroHero.tsx` while preserving the phone capture destination. Remove the extra CRM inset in `homepage-crm.css`.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyHomepage.ts` checks document requests from hero and header signup links.

## Prior art

None found.

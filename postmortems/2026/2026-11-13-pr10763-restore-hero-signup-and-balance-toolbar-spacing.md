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
source: backfilled
---

# fix(marketing): restore hero signup and balance toolbar spacing

[#10763](https://github.com/macro-inc/macro/pull/10763), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The homepage hero signup link was intercepted by the website router, changing the URL to the app's signup path while leaving an empty website shell. The CRM toolbar also had excess space above its controls.

## Fix

- Force a full-page navigation from the hero signup link while retaining the phone email-capture destination.
- Verify actual document requests from hero and header signup links in the production build checks, rather than checking only the URL.
- Remove the CRM card's extra top inset to match the toolbar's 16px bottom spacing.
- Document the navigation handoff and toolbar spacing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

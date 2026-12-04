---
pr: 9444
title: "fix(integrations): stop relinking GitHub from an agent's Connect chip"
date: 2026-11-16
area: "integrations"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/lib/queries/auth/github-link.ts"
  - "apps/web/src/lib/queries/auth/index.ts"
severity: user-facing
source: enriched
---

# fix(integrations): stop relinking GitHub from an agent's Connect chip

[#9444](https://github.com/macro-inc/macro/pull/9444), merged 2026-11-16.

## Symptom

Clicking Connect GitHub on an agent reply could navigate away even when the account was already linked.

## Root cause

The integration request treated disabled agent tools as a reason to start account linking again.

## Fix

Read the viewer's link status in `features/settings/connections/integrations-view.tsx`. Open tool settings for an existing link and preserve the link flow for an unlinked or unknown status.

## How it was found

_not recorded_

## Prevention

Add linked and unreadable status cases in `integrations-view.test.tsx`.

## Prior art

None found.

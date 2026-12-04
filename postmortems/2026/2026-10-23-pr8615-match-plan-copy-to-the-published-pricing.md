---
pr: 8615
title: "fix(onboarding): match plan copy to the published pricing"
date: 2026-10-23
area: "onboarding"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/setup/components/PlanComparison.tsx"
  - "apps/marketing/src/features/setup/components/PlanSelection.tsx"
  - "apps/marketing/src/features/setup/core/planComparison.ts"
  - "apps/web/src/features/onboarding/core/plan-comparison.ts"
  - "apps/web/src/features/onboarding/views/plan-step.tsx"
severity: user-facing
source: backfilled
---

# fix(onboarding): match plan copy to the published pricing

[#8615](https://github.com/macro-inc/macro/pull/8615), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Onboarding told new users that Pro includes **1 TB of storage** and that the free tier runs **Haiku**. Neither matches what we publish: the pricing page (`RoutePricing.tsx`), the docs billing table, and the plan catalog (`apps/web/src/features/paywall/plans.ts`) all say Pro is **100 GB** (1 TB is Max) and the free model is **Gemini Flash**.

## Fix

- `apps/web/src/features/onboarding`: plan comparison row for storage is now `5 GB / 100 GB / 1 TB`, the AI models row says Gemini Flash for free, and the Pro offer subhead says 100 GB.
- `apps/marketing/src/features/setup`: the same two corrections in the standalone site's Guest/Pro table, its intro paragraph, and the Pro selection subhead.

Copy-only; no logic changed. The paywall/billing surface still says "Access to Haiku" for the free tier — out of scope here, but worth a separate look.

[Onboarding plan comparison showing Gemini Flash for Free and 100 GB for Pro](https://cursor.com/agents/bc-636580a7-88ae-4128-b75b-ca765ae36f24/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fonboarding-plan-comparison.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-636580a7-88ae-4128-b75b-ca765ae36f24?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-636580a7-88ae-4128-b75b-ca765ae36f24&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

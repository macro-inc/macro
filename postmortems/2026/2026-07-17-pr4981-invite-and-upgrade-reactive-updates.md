---
pr: 4981
title: "fix(teams): invite and upgrade reactive updates"
date: 2026-07-17
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar-promo.tsx"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/features/paywall/use-checkout-completion-listener.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(teams): invite and upgrade reactive updates

[#4981](https://github.com/macro-inc/macro/pull/4981), merged 2026-07-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`sidebar.tsx` renders the first pending team invitation with Accept and Decline actions and disables both during mutations. `use-checkout-completion-listener.ts` refetches user information after checkout until an active or trialing license appears or the retry limit is reached.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 6485
title: "fix(mentions): an agent's hover card offers no direct message"
date: 2026-09-16
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): an agent's hover card offers no direct message

[#6485](https://github.com/macro-inc/macro/pull/6485), merged 2026-09-16.

## Symptom

A bot mention's hover card offered a DM action that opened a conversation the bot did not read.

## Root cause

`UserTooltip` relied on `canTreatAsUser`, which did not distinguish bot principals.

## Fix

`apps/web/src/lib/core/component/UserTooltip.tsx` checks `isBotPrincipalId` before rendering the DM action. Other hover card actions still use their existing conditions.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/UserTooltip.test.tsx` covers showing DM for another person and hiding it for a bot while retaining task assignment.

## Prior art

None found.

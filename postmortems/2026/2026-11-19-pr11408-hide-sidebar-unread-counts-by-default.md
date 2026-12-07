---
pr: 11408
title: "fix(notifications): hide sidebar unread counts by default"
date: 2026-11-19
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/use-navigation-unread.test.tsx"
  - "apps/web/src/components/app/use-navigation-unread.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): hide sidebar unread counts by default

[#11408](https://github.com/macro-inc/macro/pull/11408), merged 2026-11-19.

## Symptom

Desktop sidebar and mobile navigation could display inaccurate unread counts.

## Root cause

_not recorded_

## Fix

Add the default-off `enableNavigationUnreadCounts` flag and gate numbers in `use-navigation-unread.ts`. Keep unread dots driven by their existing subscription or legacy presence state.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/app/use-navigation-unread.test.tsx` for gated counts and retained dots.

## Prior art

None found.

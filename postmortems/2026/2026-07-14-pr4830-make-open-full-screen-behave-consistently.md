---
pr: 4830
title: "fix(sidebar): make open full screen behave consistently"
date: 2026-07-14
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/features/channel/sidebar/channels-unread-widget.tsx"
  - "apps/web/src/features/favorites/sidebar/favorites-section.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): make open full screen behave consistently

[#4830](https://github.com/macro-inc/macro/pull/4830), merged 2026-07-14.

## Symptom

Open fullscreen behaved differently across sidebar, channel, and favorite menus, sometimes opening a popover or spotlighting an existing split.

## Root cause

Each entry point used its own open behavior. `replaceAllSplits` reconciled an array of content and then looked up the target.

## Fix

`sidebar.tsx`, `channels-unread-widget.tsx`, and `favorites-section.tsx` use `replaceAllSplits` and offer the action when multiple splits are open. `layoutManager.ts` retains an appropriate visible split, replaces its content as needed, and clears spotlight.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/layoutManager.test.ts` covers retaining a split with matching content and replacing the first visible split when needed.

## Prior art

None found.

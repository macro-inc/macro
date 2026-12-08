---
pr: 9213
title: "fix(notifications): preserve back navigation after cold push launches"
date: 2026-10-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/features/notifications/notification-navigation-intent.test.ts"
  - "apps/web/src/features/notifications/notification-navigation-intent.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): preserve back navigation after cold push launches

[#9213](https://github.com/macro-inc/macro/pull/9213), merged 2026-10-30.

## Symptom

A cold channel push launch showed no Back chevron and gave swipe-back nowhere to return.

## Root cause

`notification-navigation-intent.ts` built a launch route with the channel as the only pane.

## Fix

The cold notification path puts Home behind the tapped channel and preserves the message target. It also reports the initial pane count.

## How it was found

_not recorded_

## Prevention

`channel-notification-navigation.test.ts` covers the cold channel launch and return through the pane stack.

## Prior art

- [#8337](https://github.com/macro-inc/macro/pull/8337): Added direct channel message navigation for iOS notifications.

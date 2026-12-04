---
pr: 7153
title: "fix(email): give emails bottom clearance above the mobile nav chrome"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.test.ts"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.ts"
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.ts"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
severity: user-facing
source: backfilled
---

# fix(email): give emails bottom clearance above the mobile nav chrome

[#7153](https://github.com/macro-inc/macro/pull/7153), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `bun run test` for `src/features/email-thread` and `src/features/email-compose`: 38 files, 297 tests, including new cases for the touch in-flow rule and for `revealDelta` against the padded scrollport.
- `bunx tsc --noEmit` and `just check` clean.
- Driven against the local stack in headless Chromium at iPhone 13 and iPad viewports, with synthetic touch drags as well as programmatic scrolling. Swept the message height in 10px steps across the viewport boundary, with a plaintext body and with a wide designed-table body, measuring the gap between the last content box and the float-region host. Also checked in isolation that WebKit and Chromium agree on a padded flex scroll container's scroll extent, to rule out an engine difference in the padding itself.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a7c7974e-9a3e-4bab-87c3-ca19c93976b4?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a7c7974e-9a3e-4bab-87c3-ca19c93976b4&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

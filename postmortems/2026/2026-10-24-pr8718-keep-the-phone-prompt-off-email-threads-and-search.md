---
pr: 8718
title: "fix(notifications): keep the phone prompt off email threads and search"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep the phone prompt off email threads and search

[#8718](https://github.com/macro-inc/macro/pull/8718), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

After #8707 the Enable Browser Notifications prompt steps aside for dialogs, popovers, drawers and the touch new-email composer. On a 390px phone it still covered the bottom of two full-frame views. On an email thread it sat over the last attachment: the forwarded event's `.ics` pill at y 584–600, where a tap hit the prompt instead. On search results it sat over everything below the fifth result, and the list cannot scroll its last rows above it, because the list's bottom padding covers the dock and search bar but not the prompt.

## Fix

- The email thread view's root carries `data-holds-prompts` on touch devices, and the phone search results root carries it always (it only renders on touch). Both prompt regions already honor the marker since #8707. A thread or search pane behind the presented pane is inert, so it doesn't hold the prompt.
- The mobile rule (`.agents/rules/web/mobile.md`) now says when to mark a full-frame touch view: when its last controls sit right above the dock. The notifications walkthrough (`docs/agent-guide/settings.md`) lists the views the prompt waits for.

Precedent: #8707's touch composer. I rejected reserving space under the prompt. It would mean adding the prompt's height to `--mobile-content-inset-bottom`, which the prompt region itself is positioned from, and it would shift every touch view whenever a prompt is queued.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

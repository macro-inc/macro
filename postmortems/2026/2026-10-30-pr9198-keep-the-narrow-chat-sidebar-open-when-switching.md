---
pr: 9198
title: "fix(channels): keep the narrow Chat sidebar open when switching tabs"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): keep the narrow Chat sidebar open when switching tabs

[#9198](https://github.com/macro-inc/macro/pull/9198), merged 2026-10-30.

## Symptom

Switching Chat sidebar tabs closed the overlay in a narrow split.

## Root cause

In `channels-view.tsx`, tab state fed `asideRequired`, and changes to that prop caused the view shell to reset the overlay.

## Fix

Move the Threads tab's pinning to `asidePinned` and derive `asideRequired` from channel selection. Tab changes can keep the overlay open.

## How it was found

_not recorded_

## Prevention

Cover the pinned and narrow overlay behavior in `apps/web/src/components/view-shell/ViewShell.test.tsx`.

## Prior art

None found.

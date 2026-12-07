---
pr: 9053
title: "fix(notifications): navigate to replies in open channel previews"
date: 2026-10-28
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(notifications): navigate to replies in open channel previews

[#9053](https://github.com/macro-inc/macro/pull/9053), merged 2026-10-28.

## Symptom

Clicking a channel message or reply notification could show Content already open and leave the channel at its previous location.

## Root cause

`createPreviewSelectionGuard` identified the open channel but handled the duplicate without forwarding the target message and thread.

## Fix

`createPreviewSelectionGuard.ts` focuses the existing channel and calls `goToChannelMessage` with the target. The source preview and passive history restoration remain available.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/createPreviewSelectionGuard.test.tsx` covers navigation to notifications in already-open channels.

## Prior art

- [#6579](https://github.com/macro-inc/macro/pull/6579): Added the no-duplicate-split behavior that this route uses.
- [#6898](https://github.com/macro-inc/macro/pull/6898): Routed Inbox previews through the shared block target.

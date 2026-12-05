---
pr: 10339
title: "fix(calls): turn off chat for guests in calls"
date: 2026-11-11
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(calls): turn off chat for guests in calls

[#10339](https://github.com/macro-inc/macro/pull/10339), merged 2026-11-11.

## Symptom

Guests in quick or scheduled calls could see raw reply and mention markup in chat messages.

## Root cause

The guest chat displayed member message content as plain text.

## Fix

`meeting-route.tsx` enables chat only for signed-in participants and stops passing guest chat state to `CallOverlay`. Guests see the existing participants-only panel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

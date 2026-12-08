---
pr: 6245
title: "fix(agent): use shared channel message width"
date: 2026-09-07
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/debug/replay/Replay.tsx"
severity: user-facing
source: enriched
---

# fix(agent): use shared channel message width

[#6245](https://github.com/macro-inc/macro/pull/6245), merged 2026-09-07.

## Symptom

On desktop, the agent transcript and composer used half their pane, which could misalign them with the channel message column.

## Root cause

The mobile layout change gave both elements their own `w-full md:w-1/2` classes.

## Fix

Use the shared `macro-message-width` utility in `Transcript.tsx`, the agent `Block.tsx` and `Replay.tsx`. The utility supplies the common desktop cap and full mobile width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6229](https://github.com/macro-inc/macro/pull/6229): Introduced the mobile layout whose width rules affected desktop agent chat.

---
pr: 13131
title: "fix(channels): keep short grouped embedded replies as tall as actions"
date: 2026-12-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/StandaloneThread/Replies.tsx"
severity: user-facing
source: enriched
---

# fix(channels): keep short grouped embedded replies as tall as actions

[#13131](https://github.com/macro-inc/macro/pull/13131), merged 2026-12-02.

## Symptom

Action buttons on adjacent one-line grouped replies could overlap in embedded message cards.

## Root cause

Grouped rows in `StandaloneThread/Replies.tsx` reserved horizontal space for pinned actions but could be shorter than their vertical footprint.

## Fix

The pinned-action row adds `min-h-10` to its existing right padding. The minimum height covers the buttons and their top offset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#13129](https://github.com/macro-inc/macro/pull/13129): preceded the pinned-action layout adjustment for embedded replies.

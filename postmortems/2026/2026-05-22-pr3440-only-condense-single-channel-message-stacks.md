---
pr: 3440
title: "fix(mobile): only condense single channel-message stacks"
date: 2026-05-22
area: "mobile"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): only condense single channel-message stacks

[#3440](https://github.com/macro-inc/macro/pull/3440), merged 2026-05-22.

## Symptom

On mobile, a single notification stack for a reply or mention could lose context when condensed into an entity row.

## Root cause

`ListEntity.tsx` selected the condensed layout based on stack count alone.

## Fix

`ListEntity` condenses a single stack only when its type is `channel_message_send`. A lone reply, mention, or other notification retains the stack layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

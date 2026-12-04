---
pr: 10143
title: "fix(channels): show the hover timestamp left of the unread dot"
date: 2026-11-09
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
severity: user-facing
source: enriched
---

# fix(channels): show the hover timestamp left of the unread dot

[#10143](https://github.com/macro-inc/macro/pull/10143), merged 2026-11-09.

## Symptom

Hovering a row in the Chat sidebar made the unread dot and other indicators jump left.

## Root cause

The timestamp came after the indicators in the trailing group.

## Fix

Put the hover timestamp first in the trailing group in `ChannelOption.tsx`. The indicators stay aligned at the trailing edge.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

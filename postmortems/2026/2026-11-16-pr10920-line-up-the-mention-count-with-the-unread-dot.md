---
pr: 10920
title: "fix(channels): line up the mention count with the unread dot"
date: 2026-11-16
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
severity: user-facing
source: enriched
---

# fix(channels): line up the mention count with the unread dot

[#10920](https://github.com/macro-inc/macro/pull/10920), merged 2026-11-16.

## Symptom

Chat sidebar rows and phone pins shifted their badge position between unread dots and mention counts.

## Root cause

The desktop dot was flush right in a wider count slot, and the phone count's padding expanded its content-box width.

## Fix

Center desktop dots within the count slot in `ChannelOption.tsx` and `ChannelFavoriteRows.tsx`. Use a border-box count badge centered on the dot in `ChannelPins.tsx`.

## How it was found

DOM measurements showed different dot and count centers on desktop and mobile.

## Prevention

No new regression test added.

## Prior art

None found.

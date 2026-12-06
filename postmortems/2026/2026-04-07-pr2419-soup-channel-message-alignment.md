---
pr: 2419
title: "fix: soup channel message alignment"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix: soup channel message alignment

[#2419](https://github.com/macro-inc/macro/pull/2419), merged 2026-04-07.

## Symptom

Channel message rows in Soup could have misaligned titles or poorly truncated previews.

## Root cause

`ListEntity.tsx` let the sender and wide-layout title shrink while giving the preview no zero minimum width.

## Fix

`ChannelMessage` prevents the sender from shrinking and gives the preview `min-w-0`. `WideLayout` keeps the title column at its allocated width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

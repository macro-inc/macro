---
pr: 13047
title: "fix(channels): offer yourself when your name is typed after from:"
date: 2026-12-02
area: "channels"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/channels.mdx"
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
severity: user-facing
source: enriched
---

# fix(channels): offer yourself when your name is typed after from:

[#13047](https://github.com/macro-inc/macro/pull/13047), merged 2026-12-02.

## Symptom

Typing the viewer's own name after `from:` in channel Find did not offer them as a sender.

## Root cause

`channel-find-query.ts` always removed the viewer before filtering members. Its special `me` option was only available for matching input.

## Fix

The viewer is included in regular name or address matching. When `me` is offered, the normal viewer row is omitted to avoid duplicates.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/channel-find-query.test.ts` checks viewer matching and the `me` case.

## Prior art

None found.

---
pr: 7486
title: "fix(mentions): offer a teammate in channel composers hosted outside a block"
date: 2026-10-05
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
severity: user-facing
source: enriched
---

# fix(mentions): offer a teammate in channel composers hosted outside a block

[#7486](https://github.com/macro-inc/macro/pull/7486), merged 2026-10-05.

## Symptom

The channel mention picker offered no `here` option when the composer was hosted in the channels view.

## Root cause

`useUsersMention` required a block ID, but `ChannelDetail` renders its channel composer outside the block context.

## Fix

Remove the block ID dependency in `MentionsMenu.tsx` and offer the group based on channel composer configuration in `useUsersMention.ts`. Keep it unavailable for other composers.

## How it was found

_not recorded_

## Prevention

`useUsersMention.test.ts` covers channel composers without a block context and non-channel composers.

## Prior art

None found.

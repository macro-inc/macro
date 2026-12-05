---
pr: 6054
title: "fix(mobile): override the native iOS long-press menu on images"
date: 2026-08-31
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/directive/touchHandler.ts"
severity: user-facing
source: enriched
---

# fix(mobile): override the native iOS long-press menu on images

[#6054](https://github.com/macro-inc/macro/pull/6054), merged 2026-08-31.

## Symptom

Long-pressing an image in the iOS app opened the native menu instead of the channel message actions.

## Root cause

WebKit's image callout remained enabled globally, and `ChannelMessage.tsx` explicitly skipped images in its long-press handler.

## Fix

`index.css` suppresses the native image callout with a zero-specificity rule. `ChannelMessage` handles image long presses like other message presses, and `touchHandler.ts` removes the unused selector option.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

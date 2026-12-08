---
pr: 9551
title: "fix(comments): keep expanded comments and Open Session inside the card"
date: 2026-11-04
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/features/channel/Message/Content.tsx"
  - "apps/web/src/features/channel/Message/tests/collapsible-content.test.tsx"
severity: user-facing
source: enriched
---

# fix(comments): keep expanded comments and Open Session inside the card

[#9551](https://github.com/macro-inc/macro/pull/9551), merged 2026-11-04.

## Symptom

Expanding a long document comment could push its margin card beyond the document. Its Open Session link could also overflow the right edge.

## Root cause

The expanded message had no internal height cap and the shared sender row did not wrap.

## Fix

Cap the expanded comment body and scroll inside the card, resetting the position when collapsed. Allow the Open Session link in `ChannelMessage.tsx` to wrap on narrow cards.

## How it was found

_not recorded_

## Prevention

Update expanded content coverage in `features/channel/Message/tests/collapsible-content.test.tsx`.

## Prior art

None found.

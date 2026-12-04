---
pr: 12911
title: "fix(channels): restore the message you left when going Back to a channel"
date: 2026-12-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): restore the message you left when going Back to a channel

[#12911](https://github.com/macro-inc/macro/pull/12911), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

After #12510, Back to a channel still opened it at its latest messages instead of the message the reader left.

## Fix

Split handles now read the navigation cause from the router, which records it with the entry change, instead of a copy the layout mirrors onto the split after the new view has already mounted. Channel hosts saw "fresh" at mount on Back, so they ignored the captured position; the mirrored `SplitState.lastNavigationCause` is removed.

## How it was found

_not recorded_

## Prevention

- New test in `view-restoration.test.tsx`: a view mounting on Back and Forward sees `history-back` / `history-forward`. It fails on the old code.
- Same browser setup with the fix, all on the `ChannelDetail` host: in the Chat view, the same row at the same offset comes back after browser Back and after the split Back hotkey (Alt+[). A conversation opened in a second split, moved to Tasks, then Back, also returns to its row. A channel opened as its own split is that host too, since `app-middleware.ts` sends `channel` blocks to `/channels/<id>`; `NewChannelBlockAdapter` reads the cause the same way at setup but was not exercised in the browser.
- Mail reads the cause at list mount (`EmailList.tsx`), so it now sees Back there. Checked with the fix: open a thread from a scrolled list, then Alt+[ returns the list to the same offset with the opened row focused; open a thread, press j 12 times (each opens the next thread as a new entry), close it with its back arrow, and the list keeps its offset with focus on the row j reached, the same result as on the old code; stepping Back through those thread entries to the list restores its own offset and focus.
- `just check`, `bun run type-check`, and vitest for split-layout, channel, channels-view, block-channel, email-view, agents-view, split-router, home and next-soup. The only failures are in `home-query.test.ts` and `soup-view-input.test.ts`, and they fail the same way on main.

- Screenshots from a local stack seeded with one channel of 60 messages (`msg 01`..`msg 60`), Chat view at 1440×900. Scrolled so `msg 11` is the top message, clicked Home, then went Back:

  | Before leaving | After browser Back (this PR) |
  | --- | --- |
  |  |  |

  | After Alt+[ (split Back, this PR) | After browser Back on main |
  | --- | --- |
  |  |  |

  With the fix, `msg 11` comes back as the top message at the same offset (111px from the top) after browser Back and after Alt+[. On main (only `layoutManager.ts` swapped for main's), the same flow reopens the channel at `msg 49`..`msg 60`.

## Prior art

_not recorded_

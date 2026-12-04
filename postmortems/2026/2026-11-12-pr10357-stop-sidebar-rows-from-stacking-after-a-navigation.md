---
pr: 10357
title: "fix(channels): stop sidebar rows from stacking after a navigation"
date: 2026-11-12
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): stop sidebar rows from stacking after a navigation

[#10357](https://github.com/macro-inc/macro/pull/10357), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Rows in the redesigned Chat sidebar could end up drawn on top of each
other, for example after opening a conversation while the section's
order changed (MACRO-5288).

Navigation runs inside a Solid transition. The rail's TanStack
virtualizer gets the new row keys as soon as the transition starts, but
the rows on screen keep showing the old keys until it commits. If a
resize is reported in that window, TanStack applies it by index. A row's
height then gets cached for whichever key now sits at its index. An
empty status row (0px) can give a conversation a 0px height, and the
next row is drawn over it. A resize observer reports only changes, so
nothing corrects the cache afterwards.

## Fix

- `ChannelRailVirtualizer`: each row records the key it shows
  (`data-key`). A custom `measureElement` uses a measurement only if that
  key matches the key the virtualizer has at that index. Otherwise it
  keeps the cached size. A row whose report was dropped is read from the
  DOM once it shows its own index again, so a real resize during the
  transition is not lost.
- Row content is keyed by the virtualizer's own row key, not
  `props.keys`, which can lag behind it during a transition.
- Regression test: a row resizes while a transition still shows the
  previous rows. On `main` the next row stacks on it.
- `apps/web/AGENTS.md`: added this gotcha to the Chat sidebar
  TanStack note.

Macro agent session: https://macro.com/app/agent/5d1546cd-2850-50eb-9058-ab6868c8530d

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts`

## Prior art

_not recorded_

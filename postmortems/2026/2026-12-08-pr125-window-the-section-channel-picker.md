---
pr: 125
title: "fix(channels): window the section channel picker so large accounts can open it"
date: 2026-12-08
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelNameDialog.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelLabelRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.tsx"
  - "apps/web/tests/functional/section-channels-picker.spec.ts"
  - "apps/web/tests/functional/section-channels-picker/fixture.tsx"
  - "apps/web/tests/functional/section-channels-picker/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "postmortems/2026/2026-12-08-pr125-window-the-section-channel-picker.md"
severity: user-facing
source: written
---

# fix(channels): window the section channel picker so large accounts can open it

[#125](https://github.com/macro-inc/macro-internal/pull/125).

## Symptom

In the sectioned Chat sidebar, clicking a section's `+` or its "Add channels"
item froze the app until it was killed, on an account with about 21,700 joined
channels.

## Root cause

`SectionChannelsPicker` rendered `<For each={visible()}>` over every eligible
joined channel from `useChannelDirectory().channels()`, one Kobalte `Checkbox`
each, with no windowing. Its eligibility filter also ran `Array.includes` over
the section's members for each channel. In headless Chromium, 21,700 joined
channels (10,849 eligible) took one 6.0 s main-thread task and 520 MB of JS
heap to open; 50,000 took 15 s and 1.1 GB.

## Fix

Render the list through `virtua`'s `Virtualizer` with a row-height hint, so
only the rows in view mount, and filter with a `Set`. The focused row stays
mounted (`keepMounted`), so keyboard focus survives scrolling it away. Opening now takes about
0.1 s and under 6 MB at every size measured. The desktop popover moved beside
the picker (`SectionChannelsPopover`) so a browser test can mount it.

## How it was found

A user report from the internal cohort; production spans showed the account's
directory size, and a browser fixture at that size reproduced the freeze.

## Prevention

`tests/functional/section-channels-picker.spec.ts` opens the popover over
21,700 channels and fails if 60 or more rows mount, before or after scrolling
to the end. It also checks that Space still toggles a focused row scrolled
out of view.

## Prior art

- [#9393](https://github.com/macro-inc/macro/pull/9393) `postmortems/2026/2026-11-03-pr9393-improve-sidebar-section-interactions.md`: added the compact picker, unwindowed.
- [#4170](https://github.com/macro-inc/macro/pull/4170) `postmortems/2026/2026-06-18-pr4170-virtualize-media-gallery-and-refactor-attachment.md`: an unbounded list rendered unvirtualized; fixed with `virtua`.

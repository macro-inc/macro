---
pr: 6338
title: "fix: tanstack virtual safari/ios scroll issues"
date: 2026-09-10
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/patches/%40tanstack%2Fvirtual-core%403.17.8.patch"
  - "apps/web/src/features/block-agent/component/Transcript.test.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/create-scroll-compensation.ts"
  - "apps/web/src/features/channel/Channel/tests/create-scroll-compensation.test.ts"
  - "apps/web/src/features/channel/Channel/tests/ios-scroll-deferral.test.ts"
  - "apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-scroll.test.ts"
  - "apps/web/src/features/channel/Channel/tests/virtualizer-follow-on-append.test.ts"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/create-input-state.ts"
  - "apps/web/src/features/channel/Input/tests/clear-composer.test.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-state.test.ts"
  - "apps/web/src/features/channel/Input/utils/clear-composer.ts"
  - "apps/web/src/features/channel/Media/MediaGrid.tsx"
  - "apps/web/src/features/channel/Media/MediaImage.tsx"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/util/scroll-intent.ts"
  - "bun.lock"
  - "docs/AGENT_GUIDE/channels.md"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
severity: user-facing
source: backfilled
---

# fix: tanstack virtual safari/ios scroll issues

[#6338](https://github.com/macro-inc/macro/pull/6338), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes Safari and iOS channel scroll jumps caused by row resizing and pagination, and preserves bottom pinning when sending messages.

  - Apply visual scroll compensation during gestures, then commit the offset once momentum settles.
  - Prefetch older history earlier to reduce pagination stops during fast scrolling.
  - Reserve image space using attachment dimensions and show stored document mention titles while previews load.
  - Clear and refocus the iOS composer without an animation-frame delay or caret-induced viewport scrolling.

We patch TanStack Virtual to address two gaps:

  - iOS scroll compensation: TanStack defers scroll corrections to protect touch momentum, but updates row positions immediately. That mismatch causes visible jumps. The patch adds an opt-out, enabled only for our shared ThreadList, which keeps row positions and logical offsets synchronized without interrupting momentum. TanStack’s default behavior remains unchanged elsewhere.
- Message acknowledgements: Replacing an optimistic message ID with its server ID changes the row key without increasing the count. TanStack previously followed only count increases, allowing remeasurement to lose the bottom pin. The patch also follows equal-count updates when the last key changes, provided the list was already pinned and following is enabled.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/Transcript.test.tsx`
- `apps/web/src/features/channel/Channel/tests/create-scroll-compensation.test.ts`
- `apps/web/src/features/channel/Channel/tests/ios-scroll-deferral.test.ts`
- `apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx`
- `apps/web/src/features/channel/Channel/tests/thread-list-scroll.test.ts`
- `apps/web/src/features/channel/Channel/tests/virtualizer-follow-on-append.test.ts`
- `apps/web/src/features/channel/Input/tests/clear-composer.test.ts`
- `apps/web/src/features/channel/Input/tests/create-input-state.test.ts`

## Prior art

_not recorded_

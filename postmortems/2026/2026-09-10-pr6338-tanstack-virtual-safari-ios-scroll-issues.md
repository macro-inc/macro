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
source: enriched
---

# fix: tanstack virtual safari/ios scroll issues

[#6338](https://github.com/macro-inc/macro/pull/6338), merged 2026-09-10.

## Symptom

Channel history could jump in Safari and iOS when rows resized or more messages loaded. A server acknowledgement could also break bottom pinning after a send.

## Root cause

The virtualizer deferred iOS scroll corrections while moving row positions immediately. It followed count increases but missed equal-count updates when the optimistic last-row key changed.

## Fix

The virtualizer patch lets `ThreadList.tsx` manage touch compensation and follows last-key changes while pinned. `create-scroll-compensation.ts` separates visual and native offsets until the gesture settles, and `ThreadList` prefetches history earlier.

## How it was found

_not recorded_

## Prevention

Tests under `apps/web/src/features/channel/Channel/tests/` cover compensation, iOS deferral, pagination, and bottom pinning. `apps/web/src/features/channel/Input/tests/clear-composer.test.ts` covers composer clearing.

## Prior art

- [#6247](https://github.com/macro-inc/macro/pull/6247): Earlier fix for channel bottom pinning.

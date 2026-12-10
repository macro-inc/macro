---
pr: 608
title: "fix(editor): batch decorator separator reads and viewport-gate offscreen mentions"
date: 2026-12-10
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/DecoratorRenderer.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/DecoratorRenderer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/LazyDecorator.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/init.ts"
  - "postmortems/2026/2026-12-10-pr608-batch-decorator-separator-reads-and-viewport-gate-offscreen-mentions.md"
severity: user-facing
source: written
---

# fix(editor): batch decorator separator reads and viewport-gate offscreen mentions

[#608](https://github.com/macro-inc/macro-internal/pull/608).

## Symptom

Opening a long Markdown document with hundreds of inline document and pull request mentions, or jumping to a comment notification on it, froze the main thread for multiple seconds and left unrasterized viewport regions blank while scrolling.

## Root cause

Two hot paths in `LexicalMarkdown` scaled poorly when `CollabProvider` mounted over a thousand inline decorators in one synchronous pass. First, `WordSeparator` (`DecoratorRenderer.tsx`) called `getComputedStyle(content).display` synchronously inside each `<Portal>`'s `onMount` between DOM insertions, forcing repeated full-document style and layout recalculations across thousands of nodes. Second, `initializeLexical` (`LexicalMarkdown/init.ts`) mounted every `DocumentMention` and `PullRequestMention` immediately instead of gating offscreen instances behind `LazyDecorator` as `StaticMarkdown.tsx` does, instantiating over a thousand `HoverCard` roots, command listeners, and preview queries at once and saturating browser HTTP concurrency with hundreds of simultaneous `/dss/foreign_entity/by_source` requests.

## Fix

Queued mounted `WordSeparator` images in `DecoratorRenderer.tsx` into a shared `queueMicrotask` pass (`flushWordSeparators`) that deduplicates `getComputedStyle` reads per decorator sibling element before applying any `.hidden = true` writes. Added `eager` and `onUpgrade` support to `LazyDecorator.tsx`, added `PullRequestMentionStatic` (`PullRequestMention.tsx`) reading the scoped `QueryClient` for cached entities and unlinked plain-link layout parity, aligned `DocumentMentionStatic` (`DocumentMention.tsx`) wrapper padding and missing/routine/whitespace branches with `DocumentMention`, and registered `LazyDocumentMention` and `LazyPullRequestMention` in `LexicalMarkdown/init.ts` with per-editor upgraded `NodeKey` tracking and synchronous upgrade on Lexical node selection.

## How it was found

Profiled in development on desktop (`1440x1000`) and phone (`390x844` touch) against a synthetic 661 KB Markdown document containing 335 headings, 666 document mentions, and 600 pull request mentions using Chrome DevTools CPU and timeline traces.

## Prevention

Added `apps/web/src/lib/core/component/LexicalMarkdown/component/core/DecoratorRenderer.test.tsx` verifying that `WordSeparator` makes zero synchronous `getComputedStyle` calls during portal mount and performs one read per unique decorator sibling before hiding block-adjacent separators, that offscreen `DocumentMentionNode` and `PullRequestMentionNode` decorators render static placeholders without backend PR fetches until selected or intersected, that upgraded state persists across node updates and selection changes, and that static placeholders preserve unlinked plain-link and empty-name skeleton parity.

## Prior art

- [#13441](https://github.com/macro-inc/macro/pull/13441) `postmortems/2026/2026-12-03-pr13441-type-and-delete-beside-mention-chips-on-android.md`: introduced `WordSeparator` `<img src="data:,">` beside editable inline decorators and hid separators adjacent to block-styled inline decorators via `getComputedStyle`.
- [#13507](https://github.com/macro-inc/macro/pull/13507): wrapped `registerEditableListener`'s setter in `DecoratorRenderer.tsx` so Lexical did not invoke the boolean return value as a cleanup function.
- [#3305](https://github.com/macro-inc/macro/pull/3305): introduced `LazyDecorator` (`rootMargin: '400px 0px'`, shared `IntersectionObserver`) and `DocumentMentionStatic` to gate offscreen mention previews in `StaticMarkdown.tsx`.
- [#3825](https://github.com/macro-inc/macro/pull/3825) `postmortems/2026/2026-06-08-pr3825-mentions-flashing-in-chat-stream.md`: read synchronously cached preview data so re-rendered mention chips do not flash fallback text.
- [#8194](https://github.com/macro-inc/macro/pull/8194) `postmortems/2026/2026-10-19-pr8194-keep-chat-visible-when-github-status-fails.md`: guarded `PullRequestMention` link-status reads with `queryReadyGate` so mounting or upgrading never suspends surrounding surfaces.
- [#8329](https://github.com/macro-inc/macro/pull/8329) `postmortems/2026/2026-10-20-pr8329-keep-failed-github-status-from-blanking-chat.md`: set `retryOnMount: false` on `PullRequestMention`'s GitHub link-status query so remounting while scrolling does not blank the host surface.

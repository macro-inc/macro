---
pr: 8570
title: "fix(editor): save titles on close and release connect-time editor state"
date: 2026-10-22
area: "editor"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/InstructionsEditor.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.test.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/lib/core/collab-surface/CollabMarkdownEditor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.tsx"
  - "apps/web/src/lib/core/util/onElementConnect.test.tsx"
  - "apps/web/src/lib/core/util/onElementConnect.ts"
  - "rules/ast-grep/ts-no-ownerless-element-connect.yml"
  - "rules/ast-grep/tsx-no-ownerless-element-connect.yml"
severity: user-facing
source: backfilled
---

# fix(editor): save titles on close and release connect-time editor state

[#8570](https://github.com/macro-inc/macro/pull/8570), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Our Lexical editors wait for their content-editable to enter the document with `onElementConnect` from `@solid-primitives/lifecycle`. A ref runs before its element is attached, so that callback almost always arrives from a `ResizeObserver`, with no Solid owner. Inside it, `onCleanup` is silently dropped and computations are never disposed. Real consequences on `main`:

- **Lost document titles.** `TitleEditor` flushed its debounced rename only from an `onCleanup` registered in the connect callback. The debounce (`@solid-primitives/scheduled`) cancels its timer on unmount, so a title typed within 400 ms of closing the document was never saved.
- **Leaked input scopes.** `MarkdownShell` reads `autofocus` while connecting. `ChannelInput` and `DiscussionInput` pass `!isTouchDevice() && (props.autofocus ?? true)`, which Solid compiles to a memo created on each read. Created without an owner, it stays subscribed to the app-lifetime touch signal and keeps the input's whole component scope alive after unmount, once per mount.
- **Skipped cleanups.** The task, skill and document title editors never released their Lexical plugins. `MarkdownEditor` and `InstructionsEditor` never disconnected their inner `ResizeObserver`.

#8549 fixes the `MarkdownShell` instance. This applies the fix to every caller and blocks new ones.

## Fix

```
before: ref(el) -> lifecycle.onElementConnect -> ResizeObserver -> callback()      Owner = null
                                                                    onCleanup: dropped
after:  ref(el) -> a teammate onElementConnect -> createCallback(callback)               captures ref's owner
                   lifecycle.onElementConnect -> ResizeObserver -> runWithOwner(owner, callback)
                                                                    onCleanup: runs on unmount
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/TitleEditor.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.tsx`
- `apps/web/src/lib/core/util/onElementConnect.test.tsx`

## Prior art

_not recorded_

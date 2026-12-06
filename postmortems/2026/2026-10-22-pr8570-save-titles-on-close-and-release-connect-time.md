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
source: enriched
---

# fix(editor): save titles on close and release connect-time editor state

[#8570](https://github.com/macro-inc/macro/pull/8570), merged 2026-10-22.

## Symptom

A document title typed just before closing could be lost. Editor mounts also leaked plugins, observers, and input computations.

## Root cause

The element connection callback could run outside its Solid owner. That dropped cleanup registrations and left computations undisposed.

## Fix

Use the owner-preserving `onElementConnect` in `apps/web/src/lib/core/util/onElementConnect.ts` across editor callers. The title cleanup can flush the pending rename and other cleanups can release their resources.

## How it was found

_not recorded_

## Prevention

Add ownership and rename coverage in `onElementConnect.test.tsx` and `TitleEditor.test.tsx`, and document the lifecycle rule in `.agents/rules/web/solid.md`.

## Prior art

- [#8549](https://github.com/macro-inc/macro/pull/8549): fixed the same ownership problem in the Markdown shell.

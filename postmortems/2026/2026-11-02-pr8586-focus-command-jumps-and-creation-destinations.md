---
pr: 8586
title: "fix(focus): focus command jumps and creation destinations"
date: 2026-11-02
area: "focus"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/should-autofocus-navigation.ts"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
  - "apps/web/src/features/block-canvas/block-embed-adapter.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/features/block-md/component/should-autofocus-document.ts"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/FavoritesCommands.tsx"
  - "apps/web/src/features/command/open-command-result.ts"
  - "apps/web/src/features/command/state.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(focus): focus command jumps and creation destinations

[#8586](https://github.com/macro-inc/macro/pull/8586), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Creating or opening content from Cmd+K could leave focus on the old control or page body. The initial fix focused every destination, including ordinary clicks and history navigation, which moved focus when the user had not asked it to.

## Fix

Each split arrival records its own navigation source and cause. Cmd+K jumps and creation flows may focus the destination; ordinary navigation and Back/Forward remain passive. The command menu releases focus to the destination after closing, including asynchronous People results and favorites.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx`
- `apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts`

## Prior art

_not recorded_

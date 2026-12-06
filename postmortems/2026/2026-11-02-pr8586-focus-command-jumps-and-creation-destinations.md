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
source: enriched
---

# fix(focus): focus command jumps and creation destinations

[#8586](https://github.com/macro-inc/macro/pull/8586), merged 2026-11-02.

## Symptom

Opening or creating an item from Cmd+K could leave focus on the old control or page body.

## Root cause

Split and editor autofocus did not reliably distinguish command and creation arrivals from ordinary route updates.

## Fix

Track each arrival's navigation source in the split layout manager. Use it to gate `splitFocusTracker` and editor autofocus, coordinating the command menu's focus release so the selected destination can take focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

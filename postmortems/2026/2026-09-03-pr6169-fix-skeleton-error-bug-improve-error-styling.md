---
pr: 6169
title: "fix(md): fix skeleton + error bug, improve error styling"
date: 2026-09-03
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/EditorSystemMessage.test.tsx"
  - "apps/web/src/features/block-md/component/EditorSystemMessage.tsx"
  - "apps/web/src/features/block-md/component/InstructionsEditor.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/markdownEditorLoadingState.test.ts"
  - "apps/web/src/features/block-md/component/markdownEditorLoadingState.ts"
severity: user-facing
source: enriched
---

# fix(md): fix skeleton + error bug, improve error styling

[#6169](https://github.com/macro-inc/macro/pull/6169), merged 2026-09-03.

## Symptom

The Markdown editor could keep showing a loading skeleton after resolving to an error.

## Root cause

The editor loading path did not use the error state to end loading.

## Fix

Use `markdownEditorLoadingState` to stop the skeleton on errors. Render editor and composer failures with the shared `EditorSystemMessage` component.

## How it was found

_not recorded_

## Prevention

Added loading-to-error coverage in `markdownEditorLoadingState.test.ts` and message variant tests in `EditorSystemMessage.test.tsx`.

## Prior art

None found.

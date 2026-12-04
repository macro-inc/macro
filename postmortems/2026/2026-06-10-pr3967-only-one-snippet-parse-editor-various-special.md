---
pr: 3967
title: "fix(snipets): only one snippet parse editor, various special case icons"
date: 2026-06-10
area: "snipets"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/command/useCommandItems.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/block-canvas/component/nodes/TextBox.tsx"
  - "js/app/packages/block-md/component/InstructionsEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/builder/buildHandleFromConfig.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/SnippetsMenu/SnippetsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/snippets/snippetsPlugin.ts"
  - "js/app/packages/entity/src/extractors/entity-icon.tsx"
  - "js/app/packages/entity/src/types/entity.ts"
  - "js/app/packages/queries/storage/keys.ts"
  - "js/app/packages/queries/storage/snippets.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(snipets): only one snippet parse editor, various special case icons

[#3967](https://github.com/macro-inc/macro/pull/3967), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

`SnippetsMenu.tsx` imported Lexical editor creation and node parsing directly for snippet insertion.

## Fix

`SnippetsMenu.tsx` removes the menu-local editor creation and parsing. The Markdown builder and editors pass `sourceDocumentId` through to the snippets plugin, and the launcher and document creation menus expose snippet actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4291
title: "fix(md): track mentions on /task create"
date: 2026-06-23
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "js/app/packages/core/comments/discussion/configured-discussion-markdown-editor.ts"
  - "js/app/packages/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/actions/actions.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/actions/types.ts"
  - "js/app/packages/core/signal/mention.ts"
severity: user-facing
source: enriched
---

# fix(md): track mentions on /task create

[#4291](https://github.com/macro-inc/macro/pull/4291), merged 2026-06-23.

## Symptom

A task created from a Markdown action could be missing from the source document's references.

## Root cause

The action menu passed only the editor to actions, leaving the task creation handler without source-document context for mention tracking.

## Fix

The Markdown action menus pass an `ActionContext` with the document and block type. The task action uses that context to track the mention, and the discussion editor opts out. The Markdown side panel switches to `useAttachmentReferencesQuery`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

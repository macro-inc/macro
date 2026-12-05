---
pr: 1432
title: "fix(md): fix enter transform condition with codebox + linebreak"
date: 2026-02-10
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/markdown-shortcuts/markdownShortcutsPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): fix enter transform condition with codebox + linebreak

[#1432](https://github.com/macro-inc/macro/pull/1432), merged 2026-02-10.

## Symptom

Pressing Enter could trigger the markdown code block transform from a node later in the paragraph.

## Root cause

The Enter handler in `registerMarkdownShortcutsPlugins` did not require the current node to be the parent's first child.

## Fix

Skip the transform when `parent.getFirstChild() !== node` in `markdownShortcutsPlugin.ts`. This limits the Enter transform to a marker at the start of the parent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 5055
title: "fix(md): drag insert indicator not disappearing on image drop"
date: 2026-07-21
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/drag-insert/dragInsertPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): drag insert indicator not disappearing on image drop

[#5055](https://github.com/macro-inc/macro/pull/5055), merged 2026-07-21.

## Symptom

The insertion indicator could remain visible after dropping an image between Markdown blocks.

## Root cause

The native drop handler in `dragInsertPlugin.ts` returned when no insertion position resolved, before clearing the indicator. A pending drag-move callback could also restore it after the drop.

## Fix

The plugin clears the drop preview even if there is no insertion position and aligns its default collision padding with file insertion. `MarkdownEditor.tsx` clears the throttled drag-move callback when dropping.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 12127
title: "fix(markdown): stop images flashing when collaborators edit"
date: 2026-11-25
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): stop images flashing when collaborators edit

[#12127](https://github.com/macro-inc/macro/pull/12127), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Images in a collaborative Markdown document flashed to their loading state (grey box and spinner) every time another client changed anything in the document: a co-editor typing, an agent editing, or the same person's other client (web and desktop). The reader does nothing; each remote update remounts every image that has no resized width or height.

## Fix

On every remote update, `$reconcileLexicalState` compares each node's live editor JSON with its new Loro state and calls `updateFromJSON` when they differ. Loro stores an unset field as `null`; since `MediaNode.updateFromJSON` maps `constrainedWidth/Height ?? undefined`, the live JSON holds `undefined`. `fast-deep-equal` treats the two as different, so every image was rewritten on every update, its decorator was rebuilt, and `MarkdownImage` mounted fresh into its loading state.

```
remote update ─▶ Loro JSON {constrainedWidth: null}
                 editor JSON {constrainedWidth: undefined}
before: deepEqual ≠ ─▶ updateFromJSON ─▶ decorator rebuilt ─▶ image remounts (flash)
after:  isSameNodeValue = ─▶ no update ─▶ image stays mounted
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

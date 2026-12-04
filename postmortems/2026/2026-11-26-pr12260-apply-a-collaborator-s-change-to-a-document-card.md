---
pr: 12260
title: "fix(md): apply a collaborator's change to a document card"
date: 2026-11-26
area: "md"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.test.ts"
  - "packages/lexical-core/nodes/DocumentCardNode.ts"
severity: user-facing
source: backfilled
---

# fix(md): apply a collaborator's change to a document card

[#12260](https://github.com/macro-inc/macro/pull/12260), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Two people with the same document open never agreed on an embedded card's
saved fields. When one panned or zoomed an embedded canvas, the other's card
kept its old view, and the next thing the other person typed anywhere in the
document wrote that old view back over the change. With both people editing,
the saved view flipped on every write, and each flip is a Loro change: in a
long editing session this grew the document's change history by tens of
thousands of changes that only moved the view back and forth.

Collaboration applies a remote node change through `updateFromJSON`. Lexical's
base `updateFromJSON` applies only node state, and `DocumentCardNode` did not
override it, so the card's own fields (`previewData`, `previewBox`,
`blockParams`, ...) stayed as they were. The mirror then diffs the whole editor
state against Loro on each local write, which puts the stale fields back.

## Fix

```
before                                  after
A zooms: previewData = v2  ──Loro──▶ B   A zooms: previewData = v2 ──Loro──▶ B
B's card keeps v1                        B's card takes v2
B types: whole-state diff writes v1      B types: diff finds nothing to change
saved view is v1 again                   saved view stays v2
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.test.ts`

## Prior art

_not recorded_

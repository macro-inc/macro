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
source: enriched
---

# fix(md): apply a collaborator's change to a document card

[#12260](https://github.com/macro-inc/macro/pull/12260), merged 2026-11-26.

## Symptom

Collaborators could see different saved views on the same embedded card and overwrite one another's changes on subsequent edits.

## Root cause

`DocumentCardNode` inherited an `updateFromJSON` method that did not apply its serialized card fields on remote updates.

## Fix

Override `updateFromJSON` to apply persisted card fields in `DocumentCardNode.ts`. Keep the viewer-resolved title local.

## How it was found

_not recorded_

## Prevention

Added remote card field coverage in `LexicalMarkdown/collaboration/reconcile.test.ts`.

## Prior art

None found.

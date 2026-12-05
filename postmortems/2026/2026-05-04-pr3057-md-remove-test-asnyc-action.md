---
pr: 3057
title: "fix-md remove test asnyc action"
date: 2026-05-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/actions/actions.ts"
severity: user-facing
source: enriched
---

# fix-md remove test asnyc action

[#3057](https://github.com/macro-inc/macro/pull/3057), merged 2026-05-04.

## Symptom

The Markdown action menu included an internal await-node test action.

## Root cause

`actions.ts` registered a test-only entry in the editor's public `ACTIONS` array.

## Fix

Remove the `await` action entry. The action menu no longer offers that test insertion.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 632
title: "fix[email]: stop email draft autofocus"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix[email]: stop email draft autofocus

[#632](https://github.com/macro-inc/macro/pull/632), merged 2025-12-15.

## Symptom

Loading an email draft could move focus into its editor.

## Root cause

`setEditorStateFromHtml` in `LexicalMarkdown/utils.ts` selected the root before inserting the parsed nodes in both branches.

## Fix

Both branches now append the parsed nodes directly to the root. Loading the draft no longer has to create an editor selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 3914
title: "fix(md): fix link auto-match bug"
date: 2026-06-09
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): fix link auto-match bug

[#3914](https://github.com/macro-inc/macro/pull/3914), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

`$convertAutoLinkToLinkNode` in `linksPlugin.ts` moved the selection to the end of the link when converting it.

## Fix

Remove `selectEnd()` from the autolink conversion, so converting the node no longer moves the caret. Remove the unused focus tracking from `registerLinksPlugin`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

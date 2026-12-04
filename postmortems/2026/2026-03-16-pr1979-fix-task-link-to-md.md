---
pr: 1979
title: "fix(ai): fix task link to md"
date: 2026-03-16
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/citationsUtils.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
severity: user-facing
source: enriched
---

# fix(ai): fix task link to md

[#1979](https://github.com/macro-inc/macro/pull/1979), merged 2026-03-16.

## Symptom

An AI citation to a task could open it as Markdown.

## Root cause

`getMdNodeCitationInfo` hard-coded `md`, and `DocumentMentionInner` used the stored block name even after the item was resolved.

## Fix

Resolve the citation's block name from the history item in `citationsUtils.ts`. In `DocumentMention.tsx`, derive the block name from the accessible loaded item and fall back to the stored name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

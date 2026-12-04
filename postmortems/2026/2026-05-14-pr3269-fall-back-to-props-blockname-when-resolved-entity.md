---
pr: 3269
title: "fix(mentions): fall back to props.blockName when resolved entity is unknown"
date: 2026-05-14
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(mentions): fall back to props.blockName when resolved entity is unknown

[#3269](https://github.com/macro-inc/macro/pull/3269), merged 2026-05-14.

## Symptom

Pasting a newly created task's link could route the mention to an unknown block.

## Root cause

A thin preview refetch could replace the optimistic entity data. `DocumentMentionInner`
accepted the resulting `unknown` classification because it only fell back for nullish
values.

## Fix

`js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx`
accepts a resolved block name only when it is known. It uses the URL-supplied
`props.blockName` otherwise.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

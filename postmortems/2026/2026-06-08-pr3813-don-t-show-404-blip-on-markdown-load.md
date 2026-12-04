---
pr: 3813
title: "fix: don't show 404 blip on markdown load"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix: don't show 404 blip on markdown load

[#3813](https://github.com/macro-inc/macro/pull/3813), merged 2026-06-08.

## Symptom

A Markdown document could briefly show a 404 while loading.

## Root cause

`BlockMarkdownContent` called `setBlockError('MISSING')` along the load path.

## Fix

`Block.tsx` disables that assignment so the transient load state does not display the missing-document error. The code leaves handling a genuinely missing document unresolved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

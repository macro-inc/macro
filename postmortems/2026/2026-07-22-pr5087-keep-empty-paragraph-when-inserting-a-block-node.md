---
pr: 5087
title: "fix(editor): keep empty paragraph when inserting a block node into an empty doc"
date: 2026-07-22
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: backfilled
---

# fix(editor): keep empty paragraph when inserting a block node into an empty doc

[#5087](https://github.com/macro-inc/macro/pull/5087), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the cursor becoming unplaceable when a decorator/block node (e.g. a pasted image, horizontal rule) is inserted into a doc containing only an empty paragraph, by inserting the new node before that paragraph instead of after it (macro-2499).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

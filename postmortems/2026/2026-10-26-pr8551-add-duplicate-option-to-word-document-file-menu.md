---
pr: 8551
title: "fix(block-write): add duplicate option to Word document file menu"
date: 2026-10-26
area: "block-write"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
severity: user-facing
source: enriched
---

# fix(block-write): add duplicate option to Word document file menu

[#8551](https://github.com/macro-inc/macro/pull/8551), merged 2026-10-26.

## Symptom

The DOCX file menu lacked Duplicate.

## Root cause

`DocxBlock.tsx` omitted the `copy` operation from the file menu.

## Fix

Add `copy` to that menu's supported operations. The existing operation renderer now displays Duplicate for DOCX files.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

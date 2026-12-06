---
pr: 1608
title: "fix(pdf): move modal wrapper to hotfix pdfs"
date: 2026-02-20
area: "pdf"
crates: []
paths:
  - "js/app/packages/block-pdf/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(pdf): move modal wrapper to hotfix pdfs

[#1608](https://github.com/macro-inc/macro/pull/1608), merged 2026-02-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `block-pdf/component/Block.tsx`, move `ModalsProvider` into the non-nested branch. The PDF document and tabs are rendered outside the provider.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4312
title: "fix(soup): preview support for github prs"
date: 2026-06-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/PreviewPanel.tsx"
severity: user-facing
source: enriched
---

# fix(soup): preview support for github prs

[#4312](https://github.com/macro-inc/macro/pull/4312), merged 2026-06-24.

## Symptom

A GitHub pull request selected in the preview pane appeared as an unknown item.

## Root cause

`PreviewPanelContent` assigned the generic `unknown` block to all foreign entities.

## Fix

Select the dedicated `pr` block for GitHub pull request entities when `USE_MACRO_PR_SUMMARY_BLOCK` is enabled. Other foreign entities use the generic block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

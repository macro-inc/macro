---
pr: 2080
title: "fix[mobile]: fix channel soup truncation"
date: 2026-03-20
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: fix channel soup truncation

[#2080](https://github.com/macro-inc/macro/pull/2080), merged 2026-03-20.

## Symptom

The sidebar showed on mobile, and narrow channel rows in Soup had message-preview truncation issues.

## Root cause

`Layout.tsx` showed the sidebar for authenticated routes without checking for mobile.

## Fix

The layout hides the desktop sidebar on mobile. In `ListEntity.tsx`, narrow channel previews include the sender name, and `theme.ts` adjusts bold text in the two-line preview.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#220](https://github.com/macro-inc/macro/pull/220): previously fixed markdown preview layout in Soup.

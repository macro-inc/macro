---
pr: 4658
title: "fix(soup): file dropzone covering preview panel preventing block drop actions"
date: 2026-07-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): file dropzone covering preview panel preventing block drop actions

[#4658](https://github.com/macro-inc/macro/pull/4658), merged 2026-07-09.

## Symptom

The file dropzone covered the Soup preview panel and blocked interaction there.

## Root cause

In `soup-view.tsx`, `SoupViewFileDropzone` wrapped the entire `SoupViewList`, including its preview pane.

## Fix

Move the dropzone inside the list layout so it covers the list region. The preview pane is outside the dropzone wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

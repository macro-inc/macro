---
pr: 3504
title: "fix(md): weird spread bug with md awareness labels"
date: 2026-05-22
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/collaboration/remote-cursor.tsx"
severity: user-facing
source: enriched
---

# fix(md): weird spread bug with md awareness labels

[#3504](https://github.com/macro-inc/macro/pull/3504), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update awareness label rendering in `js/app/packages/core/component/LexicalMarkdown/collaboration/remote-cursor.tsx`. Replace the `Show` wrapper around the remote cursor's name label and move conditional display into the label itself.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

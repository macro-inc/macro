---
pr: 8552
title: "fix(block-md): tab from the document title into the body"
date: 2026-10-22
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(block-md): tab from the document title into the body

[#8552](https://github.com/macro-inc/macro/pull/8552), merged 2026-10-22.

## Symptom

Tab from a markdown title could focus Add tags. The next Tab switched the Drive tab and closed the document.

## Root cause

The notebook shared the host split's hotkey scope, where Drive registered Tab for tab cycling. The title editor did not provide a body focus handoff.

## Fix

Handle title-to-body Tab in `TitleEditor.tsx` and override the host Tab cycling commands while `Notebook.tsx` is mounted. Preserve editor and native Tab handling within the document.

## How it was found

Hotkey logs showed the Drive tab shortcut running after focus left the title input.

## Prevention

No new regression test added.

## Prior art

None found.

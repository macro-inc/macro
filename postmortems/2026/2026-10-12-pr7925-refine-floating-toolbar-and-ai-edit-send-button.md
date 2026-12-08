---
pr: 7925
title: "fix(editor): refine floating toolbar and AI edit send button"
date: 2026-10-12
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Toolbar.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(editor): refine floating toolbar and AI edit send button

[#7925](https://github.com/macro-inc/macro/pull/7925), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update `components/ui/components/Toolbar.tsx` with a 36 px minimum control row, adjusted corners, and a bordered light surface. Use the shared Send control in `MarkdownPopup.tsx` and disable it for an empty or whitespace-only instruction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

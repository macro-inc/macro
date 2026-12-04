---
pr: 10587
title: "fix(agents): edit a queued message in place without repeating its text"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/queued.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/queued.html"
  - "apps/web/src/features/block-agent/browser-test/queued.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): edit a queued message in place without repeating its text

[#10587](https://github.com/macro-inc/macro/pull/10587), merged 2026-11-13.

## Symptom

Editing a queued agent message displayed the text twice and could send edits on an untouched row. There was no cancel action.

## Root cause

The editor mounted beneath the preview and a debounce autosaved reserialized Markdown.

## Fix

Replace the preview with the editor in `QueuedPrompts.tsx` and remove debounced autosave. Save on Enter or leaving the row, and restore the prior text on Escape.

## How it was found

_not recorded_

## Prevention

Cover the edit lifecycle in `QueuedPrompts.test.tsx` and `queued.browser.e2e.ts`.

## Prior art

- [#7415](https://github.com/macro-inc/macro/pull/7415): changed the queued prompt preview in the same row.

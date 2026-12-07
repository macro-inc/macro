---
pr: 14641
title: "fix(markdown): keep deleted phone documents and tasks out of history"
date: 2026-12-07
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/features/block-md/component/Block.tsx"
  - "apps/web/src/features/block-md/leave-deleted-markdown-block.ts"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(markdown): keep deleted phone documents and tasks out of history

[#14641](https://github.com/macro-inc/macro/pull/14641), opened 2026-12-07.

## Symptom

A document or task deleted from its standalone phone page could be reopened with browser Back, including its cached content.

## Root cause

The mobile markdown block supplied no deletion callback to its title menu. The generic fallback returned to a list or reset the split to Home without removing all route aliases from browser history.

## Fix

Give legacy mobile markdown/task blocks a deletion callback that preserves the existing destination, waits for navigation, then invokes shared deleted-entry cleanup. Hosted and desktop callbacks remain unchanged.

## How it was found

Reproduced with disposable documents and tasks at 390px touch on a development preview, including fresh tabs containing only the preview origin.

## Prevention

Real-router tests cover direct legacy document/task links and task aliases. All three fail with history cleanup removed and pass with it restored. Browser verification also checks Back/Forward and reload.

## Prior art

- #14567: Shared document/task deletion helper; legacy phone block callbacks remained uncovered.
- #13759: Capture identifiers before navigation can dispose the menu, and cover legacy aliases.
- #13781: Navigation alone does not prevent browser history from reopening deleted entries.
- #14371: Distinguish lone-pane fallback from closing a sibling pane.
- #14436: Persist deleted-entry skipping across reloads.

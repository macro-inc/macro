---
pr: 8549
title: "fix(web): release unmounted editor and list state"
date: 2026-10-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.test.tsx"
  - "apps/web/src/lib/queries/agent-session/preview.test.ts"
  - "apps/web/src/lib/queries/agent-session/preview.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(web): release unmounted editor and list state

[#8549](https://github.com/macro-inc/macro/pull/8549), merged 2026-10-23.

## Symptom

After navigation away from an editor or list, its state could remain in memory.

## Root cause

Persistent list callbacks retained mounted-view closures, and cached query functions captured component accessors.

## Fix

The list hotkey code isolates persistent callbacks and clears the virtualizer on unmount. Scheduling and preview queries use resolved request values, and Markdown editor startup uses the owner-aware connection helper.

## How it was found

Heap inspection found retired lists and component accessors retained by callbacks.

## Prevention

Tests cover list cleanup in `apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts`, editor subscriptions in `apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.test.tsx`, and request values in scheduling and session preview tests.

## Prior art

None found.

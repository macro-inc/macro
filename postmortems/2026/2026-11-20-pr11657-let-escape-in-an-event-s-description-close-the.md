---
pr: 11657
title: "fix(calendar): let Escape in an event's description close the editor"
date: 2026-11-20
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-parts.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.escape.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): let Escape in an event's description close the editor

[#11657](https://github.com/macro-inc/macro/pull/11657), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Escape typed in an event's description did nothing, because the description editor (`MarkdownTextarea`) stops every keydown from leaving it, so the dialog around the event editor never saw it. `MarkdownTextarea` now takes an opt-in `releaseEscape`: an Escape that none of the editor's own menus claimed (they take it at a higher Lexical priority while open) bubbles out as it does from a plain input, so the description closes its menu first and then the editor, with the same discard prompt as from the title; only the event description turns it on.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.description.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.escape.test.tsx`

## Prior art

_not recorded_

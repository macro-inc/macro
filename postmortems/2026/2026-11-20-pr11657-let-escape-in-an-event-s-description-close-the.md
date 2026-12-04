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
source: enriched
---

# fix(calendar): let Escape in an event's description close the editor

[#11657](https://github.com/macro-inc/macro/pull/11657), merged 2026-11-20.

## Symptom

Pressing Escape in a calendar event description did not close the event editor.

## Root cause

`MarkdownTextarea` stopped all editor keydown propagation, so the enclosing dialog could not receive Escape.

## Fix

`MarkdownTextarea.tsx` adds an opt-in `releaseEscape` path for Escape events that no editor menu claims. `event-form-parts.tsx` enables it on the description.

## How it was found

_not recorded_

## Prevention

`EventForm.description.test.tsx` and `MarkdownTextarea.escape.test.tsx` cover Escape propagation and editor handling.

## Prior art

None found.

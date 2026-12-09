---
pr: 8876
title: "fix(calendar): cache meeting notes and reflect inherited team access"
date: 2026-10-26
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownReferencesSection.tsx"
  - "apps/web/src/features/calendar-notes/calendar-meeting-notes.tsx"
  - "apps/web/src/features/calendar-notes/components/document-notes-section.tsx"
  - "apps/web/src/features/calendar-notes/components/note-dialog.tsx"
  - "apps/web/src/features/calendar-notes/components/notes-section.tsx"
  - "apps/web/src/features/calendar-notes/context/notes-source.ts"
  - "apps/web/src/features/calendar-notes/document-meeting-notes.test.tsx"
  - "apps/web/src/features/calendar-notes/document-meeting-notes.tsx"
  - "apps/web/src/features/calendar-notes/meeting-reference.tsx"
  - "apps/web/src/features/calendar-notes/primitives/document-notes-controller.ts"
  - "apps/web/src/features/calendar-notes/primitives/notes-controller.test.ts"
  - "apps/web/src/features/calendar-notes/primitives/notes-controller.ts"
  - "apps/web/src/features/calendar-notes/queries/local-note-search.ts"
  - "apps/web/src/features/calendar-notes/queries/notes-source.test.tsx"
  - "apps/web/src/features/calendar-notes/queries/notes-source.ts"
  - "apps/web/src/features/calendar-notes/views/document-notes.test.tsx"
  - "apps/web/src/features/calendar-notes/views/document-notes.tsx"
  - "apps/web/src/features/calendar-notes/views/meeting-notes.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/media/calendar-notes/search-cached-results.png"
  - "docs/agent-guide/media/calendar-notes/sharing-team-access.png"
  - "docs/architecture/calendar-meeting-notes.md"
severity: user-facing
source: enriched
---

# fix(calendar): cache meeting notes and reflect inherited team access

[#8876](https://github.com/macro-inc/macro/pull/8876), merged 2026-10-26.

## Symptom

Reopening events and searching notes caused loading placeholders to replace useful content. Meeting-derived sharing still showed Team access as None and dimmed Unlink.

## Root cause

The notes view discarded usable data across opens and searches, and the sharing summary did not count meeting-derived access separately from direct grants.

## Fix

Keep cached note reads and search matches visible in `features/calendar-notes/`. Show meeting-derived viewing in the document Team access summary, keep Unlink available during saves, and wait for links to resolve before linking a note.

## How it was found

_not recorded_

## Prevention

Extend `notes-controller.test.ts`, `notes-source.test.tsx`, `document-meeting-notes.test.tsx`, and `ShareButton.test.tsx`.

## Prior art

- [#8863](https://github.com/macro-inc/macro/pull/8863): Earlier change to meeting note layout and sharing.

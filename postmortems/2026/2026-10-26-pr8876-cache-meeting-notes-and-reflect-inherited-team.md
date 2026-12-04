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
source: backfilled
---

# fix(calendar): cache meeting notes and reflect inherited team access

[#8876](https://github.com/macro-inc/macro/pull/8876), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Reopening an event discarded its notes cache, and each note search replaced results with skeletons. In Share, checking “Also share with Macro” still left Team access showing None and dimmed the unrelated Unlink button.

## Fix

- Cache meeting notes across opens and keep Create/Link available while notes load. A small inline indicator avoids resizing event details for a loading skeleton.
- Show owned Markdown candidates from the existing Quick Access cache immediately, then add server title results. Preserve matching results during debounced requests and reuse recent searches without carrying data across accounts.
- Wait for existing meeting links before allowing submission, and reject an already-linked selection so an early click cannot overwrite its team grant.
- Show **View via meeting** in Team access, preserve independent direct access, and keep Unlink mounted and usable while a team change saves. A failed refresh keeps cached rows visible without treating their grants as confirmed.
- Distinguish missing reference fields during a backend rollout from denied access, with Retry on the existing links query.
- Trace picker server reads with meeting IDs, counts, and outcomes without recording query text.
- Update the calendar guide and architecture documentation. Meeting References remain in the separate, merged [#8870](https://github.com/macro-inc/macro/pull/8870).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-notes/document-meeting-notes.test.tsx`
- `apps/web/src/features/calendar-notes/primitives/notes-controller.test.ts`
- `apps/web/src/features/calendar-notes/queries/notes-source.test.tsx`
- `apps/web/src/features/calendar-notes/views/document-notes.test.tsx`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_

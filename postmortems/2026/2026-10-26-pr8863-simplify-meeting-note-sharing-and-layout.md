---
pr: 8863
title: "fix(calendar): simplify meeting note sharing and layout"
date: 2026-10-26
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
  - "apps/web/src/features/calendar-notes/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-notes/browser-test/notes.browser.e2e.ts"
  - "apps/web/src/features/calendar-notes/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-notes/calendar-meeting-notes.tsx"
  - "apps/web/src/features/calendar-notes/components/document-notes-section.tsx"
  - "apps/web/src/features/calendar-notes/components/note-dialog.tsx"
  - "apps/web/src/features/calendar-notes/components/notes-section.tsx"
  - "apps/web/src/features/calendar-notes/context/notes-source.ts"
  - "apps/web/src/features/calendar-notes/primitives/document-notes-controller.ts"
  - "apps/web/src/features/calendar-notes/primitives/notes-controller.ts"
  - "apps/web/src/features/calendar-notes/queries/notes-source.ts"
  - "apps/web/src/features/calendar-notes/tests/fake-source.ts"
  - "apps/web/src/features/calendar-notes/views/document-notes.tsx"
  - "apps/web/src/features/calendar-notes/views/meeting-notes.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/media/calendar-notes/desktop.png"
  - "docs/agent-guide/media/calendar-notes/link-desktop.png"
  - "docs/agent-guide/media/calendar-notes/link-phone.png"
  - "docs/agent-guide/media/calendar-notes/phone.png"
  - "docs/architecture/calendar-meeting-notes.md"
severity: user-facing
source: backfilled
---

# fix(calendar): simplify meeting note sharing and layout

[#8863](https://github.com/macro-inc/macro/pull/8863), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Long note titles pushed Options outside calendar event details. A separate note-access dialog duplicated document sharing, and the small picker and redundant hover tooltips made linking harder to use.

## Fix

- Keep labeled, outlined Options buttons aligned beside truncated titles, with matching Create and Link actions.
- Open the existing document Share dialog; keep optional per-meeting team access in its Meeting links section.
- Read permissions and Markdown capabilities from the target note when Share opens from Calendar.
- Keep the event open when dismissing its note’s Share sheet on a phone.
- Enlarge the picker, preserve fixed search/sharing/actions on short screens, and remove redundant tooltips and copy.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/fixture.tsx`
- `apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts`
- `apps/web/src/features/calendar-notes/browser-test/fixture.tsx`
- `apps/web/src/features/calendar-notes/browser-test/notes.browser.e2e.ts`
- `apps/web/src/features/calendar-notes/browser-test/preview-adapters.tsx`
- `apps/web/src/features/calendar-notes/tests/fake-source.ts`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_

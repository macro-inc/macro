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
source: enriched
---

# fix(calendar): simplify meeting note sharing and layout

[#8863](https://github.com/macro-inc/macro/pull/8863), merged 2026-10-26.

## Symptom

Long note titles pushed Options out of calendar event details. Closing a note's Share sheet on a phone could also dismiss the event behind it.

## Root cause

Meeting note access used a separate dialog, and the stacked drawer guard omitted `pointerup` after a dismissing tap.

## Fix

`calendar-meeting-notes.tsx` opens the document Share dialog using the target note's permissions. The note row truncates long titles beside a fixed Options control and expands the picker. `MobileDrawer.tsx` also captures the remaining `pointerup` on dismiss.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-notes/browser-test/notes.browser.e2e.ts` and the mobile `stacked-sheets.browser.e2e.ts` cover sharing and stacked dismissal.

## Prior art

- [#8709](https://github.com/macro-inc/macro/pull/8709): Added the underlying stacked sheet tap guard.

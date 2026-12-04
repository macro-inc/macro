---
pr: 12315
title: "fix(calendar): hold Teams removal on Outlook and follow the redesign in browser tests"
date: 2026-11-29
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/stubs/calendar-contexts.ts"
  - "apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/actions/ComposerSubmit.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerConference.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerNotices.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenTime.tsx"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-conference.ts"
  - "apps/web/src/features/calendar/views/composer/DesktopComposer.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerConference.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "apps/web/tests/email-e2e/harness/event-composer.ts"
  - "apps/web/tests/email-e2e/harness/states-elsewhere.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts"
  - "apps/web/tests/email-e2e/states-elsewhere-surfaces.spec.ts"
  - "apps/web/tests/email-e2e/ways-compose2-editor.spec.ts"
  - "apps/web/tests/email-e2e/ways-compose3-keys.spec.ts"
  - "apps/web/tests/email-e2e/ways-elsewhere-surfaces.spec.ts"
  - "apps/web/tests/email-e2e/ways-organise-share.spec.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): hold Teams removal on Outlook and follow the redesign in browser tests

[#12315](https://github.com/macro-inc/macro/pull/12315), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

The `Email end-to-end (browser)` workflow has failed on every push to `main` since the calendar redesign (#11964, 7b6439a6aa9). Six email-e2e specs, the coverage job and the calendar browser fixtures (`composer.browser.e2e.ts`, which stops the rest of shard 1) fail.

Going through them one by one, most failures follow intended redesign changes: guests summarised by name, the setup status always above the grid, the folded When summary, the recurring Save menu, the split meridiem, the phone's time buttons, the new date format and the en dash. Two are regressions in the redesign itself:

- Turning Teams off on an existing Outlook event no longer held Save, so the composer sent a change that Outlook refuses. It also offered other meeting providers, which Outlook can't switch to on an existing event either.
- The desktop time list closed again on the first click: focusing the field opened the list, and Kobalte then saw that same focus as focus outside the list.

## Fix

- `WhenTime.tsx`: the time list ignores focus inside its own field, so one click opens it.
- Teams on Outlook (`create-composer-conference.ts`, `create-calendar-composer.ts`, `ComposerConference.tsx`, `ComposerNotices.tsx`, `ComposerSubmit.tsx`, the phone conference sheet):
  - The conference choice offers only the event's meeting or `No meeting link` (`keepOrRemoveOnly`).
  - While removal is pending, Save, Enter and the recurring Save menu are held (`conferenceRemovalPending`), and a notice explains the replacement and offers `Undo`.
  - `Replace without meeting`, after the notice, still prepares the replacement. The note shown before Teams is turned off now names that action instead of the old form's `Replace event`.
  - Two `EventForm` tests cover the change: Outlook holds Save until Undo, and Google removes Meet with an ordinary save.
- Calendar browser fixtures (`src/features/calendar/browser-test/`):
  - They follow the redesigned composer: the When summary, Repeats, the meridiem split, the recurring Save menu, the menu or phone buttons for conferencing, the event card's date format, the en dash.
  - A navigation-context stub lets the team out-of-office hook mount in the fixture.
- Email e2e (`tests/email-e2e/`):
  - The guest checks find the composer's guest summary by the guests it names (`harness/event-composer.ts`).
  - The setup-status checks find the notice above the grid (`calendarSetup`), no longer inside the `Calendar periods` region.
  - The full-stack calendar spec and the coverage manifest's setup row are updated to match.
- `docs/agent-guide/calendar.md` describes Teams removal in the redesigned composer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/stubs/calendar-contexts.ts`
- `apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/vite.config.ts`
- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`
- `apps/web/tests/email-e2e/harness/event-composer.ts`
- `apps/web/tests/email-e2e/harness/states-elsewhere.ts`
- `apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts`
- `apps/web/tests/email-e2e/states-elsewhere-surfaces.spec.ts`
- `apps/web/tests/email-e2e/ways-compose2-editor.spec.ts`
- `apps/web/tests/email-e2e/ways-compose3-keys.spec.ts`
- `apps/web/tests/email-e2e/ways-elsewhere-surfaces.spec.ts`
- `apps/web/tests/email-e2e/ways-organise-share.spec.ts`

## Prior art

_not recorded_

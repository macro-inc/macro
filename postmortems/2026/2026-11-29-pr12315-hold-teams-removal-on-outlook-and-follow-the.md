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
source: enriched
---

# fix(calendar): hold Teams removal on Outlook and follow the redesign in browser tests

[#12315](https://github.com/macro-inc/macro/pull/12315), merged 2026-11-29.

## Symptom

The redesigned calendar could send Outlook an unsupported Teams removal or provider switch. On desktop the time list could close on its first click.

## Root cause

The composer lost the conference removal guard, and its time popover interpreted focus inside its own field as outside focus.

## Fix

Disable Save while conference removal is pending and restrict existing Outlook conference choices. In `WhenTime.tsx`, ignore focus inside the time field and update browser expectations for intentional redesign changes.

## How it was found

Email end-to-end failures on main since the calendar redesign led to reviewing the browser cases.

## Prevention

`apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts` and `components/composer/EventForm.test.tsx` cover redesigned composer behavior.

## Prior art

- [#11964](https://github.com/macro-inc/macro/pull/11964): It introduced the calendar redesign.

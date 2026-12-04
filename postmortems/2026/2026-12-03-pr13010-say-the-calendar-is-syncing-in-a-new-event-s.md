---
pr: 13010
title: "fix(calendar): say the calendar is syncing in a new event's composer"
date: 2026-12-03
area: "calendar"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/calendar/browser-test/calendar-routes.ts"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/composer.tsx"
  - "apps/web/src/features/calendar/components/composer/actions/ComposerSubmit.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFooter.tsx"
  - "apps/web/src/features/calendar/core/composer.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer-setup.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerCalendar.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
severity: user-facing
source: enriched
---

# fix(calendar): say the calendar is syncing in a new event's composer

[#13010](https://github.com/macro-inc/macro/pull/13010), merged 2026-12-03.

## Symptom

The redesigned event composer lost its syncing state for a new event while the first writable calendar was importing. A nightly invitation test also expected the old date format.

## Root cause

The setup replaced `EventForm` without carrying over its first-sync condition, and the invitation assertion still expected a full month name.

## Fix

New-event setup reads `useCalendarFirstSync` when no calendar options are present. The composer renders a syncing state until setup becomes available, and the invitation test uses the redesigned date format.

## How it was found

Nightly full-stack email tests failed for both Gmail and Outlook.

## Prevention

`apps/web/tests/email-e2e/full-stack-calendar.spec.ts` exercises arrival of the first writable calendar and opening invitation details.

## Prior art

- [#11964](https://github.com/macro-inc/macro/pull/11964): Introduced the calendar composer redesign that dropped the first-sync state.

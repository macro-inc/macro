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
source: backfilled
---

# fix(calendar): say the calendar is syncing in a new event's composer

[#13010](https://github.com/macro-inc/macro/pull/13010), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createCalendarComposerSetup`, which both the standalone and agent composers use, now reads `useCalendarFirstSync` for a new event that has no calendar options. This is the same condition the old form used. The model carries it as the `calendarFirstSync` option, so `createCalendarComposer` keeps owning no queries. The shared parts react to it the way the old form did:

- `ComposerSubmit` shows **Syncing your calendar…** (`role="status"`) in place of **Create event**, on desktop and in the phone sheet's footer.
- The calendar row is hidden: the phone sheet's row, and on desktop the row inside the expanded calendar group. The collapsed desktop group shows only its reminder, busy and visibility summary, so it doesn't say **Choose calendar** with nothing to choose. It stays one button throughout, so focus on it survives the sync ending.
- `submitWithScope` refuses while the state holds, so Enter in the title can't submit either.
- The draft is kept, and everything comes back once the calendar arrives.

The text is the string the old form and the invitation card already use, now `t('calendar.syncingCalendar')` because the composer is translated. The invitation card is not translated yet and keeps its own copy.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx`
- `apps/web/src/features/calendar/browser-test/calendar-routes.ts`
- `apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/composer.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`
- `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`

## Prior art

_not recorded_

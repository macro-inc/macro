---
pr: 13062
title: "fix(calendar): let Connect calendar grant access to a connected inbox"
date: 2026-12-03
area: "calendar"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/docs/product/calendar.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/hooks/use-connect-calendar.test.ts"
  - "apps/web/src/features/calendar/hooks/use-connect-calendar.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
  - "apps/web/src/features/scheduling/scheduling.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/lib/core/email-link/ProviderDialog.tsx"
  - "apps/web/src/lib/core/email-link/browser-test/account-chooser.browser.e2e.ts"
  - "apps/web/src/lib/core/email-link/browser-test/account-chooser.html"
  - "apps/web/src/lib/core/email-link/browser-test/account-chooser.tsx"
  - "apps/web/src/lib/core/email-link/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): let Connect calendar grant access to a connected inbox

[#13062](https://github.com/macro-inc/macro/pull/13062), merged 2026-12-03.

## Symptom

Connect Calendar in Booking Links sent users with an existing inbox to a new account chooser.

## Root cause

The action always started a fresh combined email and calendar connection without using the calendar status already computed for owned inboxes.

## Fix

`use-connect-calendar.ts` selects an existing inbox that needs calendar access or reconnection and starts the corresponding consent. It uses the new-account chooser with a calendar title when no existing inbox qualifies.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/hooks/use-connect-calendar.test.ts` checks account and consent selection. Calendar promotion, sidebar, and chooser tests update integration coverage.

## Prior art

None found.

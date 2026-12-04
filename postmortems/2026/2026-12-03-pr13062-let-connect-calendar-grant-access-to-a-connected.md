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
source: backfilled
---

# fix(calendar): let Connect calendar grant access to a connected inbox

[#13062](https://github.com/macro-inc/macro/pull/13062), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

**Connect calendar** in Calendar's **Booking links** always started a brand-new account connection through the shared account chooser, titled "Connect email". Someone whose connected inbox only lacks calendar access was sent to connect another account, while the same page's "Enable calendar" prompt offers **Grant access** for the inbox they already have.

## Fix

Connect calendar now picks its consent from the person's own inboxes, using the same classification the calendar settings menu and the sidebar's calendar card already use (`toCalendarAccounts`):

```
own inboxes (primary first)
  └─ one without working calendar access (enable / reconnect)?
       prefer one whose calendar the person did not turn off
       yes → that inbox's consent: its provider, its address preselected,
             `calendar` scopes (`gmail_and_calendar` if its grant expired)
             = what Grant access / Reconnect runs, no chooser
       no  → new account, `gmail_and_calendar`, chooser titled "Connect calendar"
```

When the inbox list hasn't loaded yet, Connect calendar waits for it, as the account chooser's own duplicate-inbox check does; a list that still can't be read connects a new account, as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`
- `apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx`
- `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx`
- `apps/web/src/features/calendar/browser-test/vite.config.ts`
- `apps/web/src/features/calendar/hooks/use-connect-calendar.test.ts`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`
- `apps/web/src/lib/core/email-link/browser-test/account-chooser.browser.e2e.ts`
- `apps/web/src/lib/core/email-link/browser-test/account-chooser.html`
- `apps/web/src/lib/core/email-link/browser-test/account-chooser.tsx`
- `apps/web/src/lib/core/email-link/browser-test/playwright.config.ts`

## Prior art

_not recorded_

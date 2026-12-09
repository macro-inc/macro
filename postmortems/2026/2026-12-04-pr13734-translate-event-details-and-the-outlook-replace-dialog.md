---
pr: 13734
title: "fix(calendar): translate event details and the Outlook Replace dialog"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-team/components/team-event-details.tsx"
  - "apps/web/src/features/calendar-view/browser-test/language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/EventJoinRequests.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/use-forward-event-email.ts"
  - "apps/web/src/features/calendar-view/copy-event-mention.ts"
  - "apps/web/src/features/calendar-view/copy-guest-emails.ts"
  - "apps/web/src/features/calendar-view/download-event-ics.ts"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/team-ooo.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "apps/web/src/features/calendar/components/EventRsvpScopeDialog.tsx"
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerReminderSelect.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDropTarget.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerReminderPill.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerReminders.tsx"
  - "apps/web/src/features/calendar/context/event-replacement-source.ts"
  - "apps/web/src/features/calendar/hooks/create-calendar-rsvp-controller.ts"
  - "apps/web/src/features/calendar/hooks/create-guest-invite-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/primitives/create-event-replacement.ts"
  - "apps/web/src/features/calendar/utils/event-attribution.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/calendar/utils/event-reminders.ts"
  - "apps/web/src/features/calendar/views/composer/StandaloneComposerActions.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerReminders.tsx"
  - "apps/web/src/features/calendar/views/event-replacement.tsx"
  - "apps/web/src/features/email-compose/browser-test/calendar-replacement.browser.e2e.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/lib/i18n/i18n.ts"
  - "apps/web/src/lib/i18n/index.ts"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "postmortems/2026/2026-12-04-pr13734-translate-event-details-and-the-outlook-replace-dialog.md"
severity: user-facing
source: written
---

# fix(calendar): translate event details and the Outlook Replace dialog

[#13734](https://github.com/macro-inc/macro/pull/13734), merged 2026-12-04.

## Symptom

In every interface language but English, the calendar's event details (the
desktop popover, the phone sheet, the guest list, RSVP, delete and
join-request parts they open), a teammate's shared event card and the
Outlook "Replace Outlook event" dialog showed English labels ("Organizer",
"Optional", "Join meeting", "Original time", "One event", "Checking
Outlook…") beside translated calendar views and dates. Their schedule line
and repeat rule kept English variants on these surfaces only.

## Root cause

These surfaces predate the interface languages (#8288) and render English
string literals, label constants built at module load, and English plurals
(`plural()`). The calendar views around them were translated piecemeal
(#13516, #13598, #13652, #13709), each leaving event details out of scope
and pinning the parts it shared to English (`formatEventScheduleInEnglish`,
`eventRecurrenceDescriptionInEnglish`) so details never mixed languages.

Some parts are shared with surfaces that are still English (the composer's
forward action, reminder labels, guest restrictions and drag-to-dock
target; the email invitation card's RSVP), so translating them in place
would have mixed languages there instead.

## Fix

Every label on these surfaces renders with `t()` from `calendar.*` messages,
translated into all 20 interface languages, with dates in `formatLocale()`;
the schedule line uses `formatEventSchedule` and the repeat line
`eventRecurrenceDescription`. Labels built in module constants became
functions read where they render. Messages whose wording depends on a count
are plural messages (guest counts, sent and forwarded invitations, join
requests, the replacement notice and progress). Errors that carried English
text (RSVP failures, replacement steps, guest restrictions) now carry a kind
and are worded where they show; a provider's own explanation of a failed
replacement step is shown under the translated one.

Shared parts take an `english` option (`inEnglishWhen`) or an `InEnglish`
variant that the composer and the email invitation card set, so those stay
English until they are translated whole. Toasts follow the interface
language whatever surface raised them.

## How it was found

Dev checks of the translated calendar views in German and Japanese.

## Prevention

`calendar-view/browser-test/language.browser.e2e.ts` opens event details in
German and Japanese on desktop and phone and checks the header actions, the
guest list, RSVP, the delete confirmation and both guest editors;
`team-ooo.browser.e2e.ts` checks a teammate's card and
`calendar-replacement.browser.e2e.ts` the Replace dialog in both languages.
Each fails on the code before this fix. The web and calendar `AGENTS.md`
record which calendar surfaces are translated and the `english` option for
parts they share with the composer and the invitation card.

## Prior art

- #13652 split the schedule line into `formatEventSchedule` and an English
  variant for event details; this switches details to the translated one.
- #13709 did the same for the repeat rule and the team time-off list.
- #13598 translated the new-event label and the team time-off list and left
  the teammate card out.
- #13516 translated the month's "+N more" link through FullCalendar options.
- #11673 made the Replace dialog show its time like the event card, through
  the schedule line that was later pinned to English there.
- #10823 translated the database answer card whole, with de/ja browser
  checks, the pattern these tests follow.
- #8288 introduced interface languages and `inEnglish()`.

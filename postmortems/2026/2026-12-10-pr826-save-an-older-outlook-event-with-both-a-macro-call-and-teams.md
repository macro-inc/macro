---
pr: 826
title: "fix(calendar): save an older Outlook event that has both a Macro call and Teams"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/parts/ComposerNotices.tsx"
  - "apps/web/src/features/calendar/core/composer.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.test.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/views/composer/create-standalone-composer-setup.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr826-save-an-older-outlook-event-with-both-a-macro-call-and-teams.md"
severity: user-facing
source: written
---

# fix(calendar): save an older Outlook event that has both a Macro call and Teams

[#826](https://github.com/macro-inc/macro-internal/pull/826).

## Symptom

Some older Outlook events carry both a generated Macro call link and a Teams
meeting. Every save of such an event failed, even one that only changed the
title, with "Microsoft does not allow removing an online meeting from an
existing event", so the event could not be edited at all.

## Root cause

The editor opens such an event on Macro call. The form leaves `conference` out
of its values when the provider part of the choice is unchanged, and Macro call
counts as no provider, so keeping the Macro call and turning the call off looked
the same. `callPlan` in `use-event-editor.ts` then fell back to the saved
provider state and sent `conference: "none"` whenever the event held a provider
meeting and the choice was Macro call or none. The Outlook adapter refuses
removing an online meeting, so the whole update failed. The Teams lock in the
composer only covered events that opened on Teams.

## Fix

`callPlan` sends a conference removal only when the choice differs from the
call the event opened with, so a save that keeps the Macro call leaves the
provider meeting alone. The composer learns the saved provider meeting
(`existingConference.provider`); on a calendar that cannot remove a conference,
turning the call off on an event holding Teams now shows the same notice,
disabled Save and `Replace without meeting` as a Teams-only event.

## How it was found

Code reading while fixing the Macro call create path (#728). Production holds
no record of the refusal message, so the number of refused saves is unknown.

## Prevention

`use-event-editor.test.ts` checks that a save keeping the Macro call on an
event with Meet or Teams sends no `conference`; `create-calendar-composer.test.ts`
checks the removal hold on an Outlook event with both calls. Both failed before
the fix.

## Prior art

- [#728](https://github.com/macro-inc/macro-internal/pull/728): left `conference` out when an edit adds a Macro call, but not when an edit keeps one on an event that also holds a provider meeting.
- [macro#12315](https://github.com/macro-inc/macro/pull/12315): holds Teams removal on Outlook in the editor; the rule has to hold where the request is built.
- [macro#11654](https://github.com/macro-inc/macro/pull/11654): turning Teams off replaces an Outlook event; reused here.
- [macro#11675](https://github.com/macro-inc/macro/pull/11675): the same Outlook adapter path for conference changes.
- [macro#8187](https://github.com/macro-inc/macro/pull/8187), [macro#10313](https://github.com/macro-inc/macro/pull/10313): an event holds a Macro call or a provider meeting, not both; older events predate the rule.

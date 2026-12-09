---
pr: 13779
title: "fix(calendar): draft events in your time zone and language"
date: 2026-12-04
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/features/universal-input/event-schedule.ts"
  - "apps/web/src/features/universal-input/inference.ts"
  - "apps/web/src/features/universal-input/views/calendar-draft.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/features/calendar/primitives/create-agent-composer.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/components/date-time-range/time-input.tsx"
severity: user-facing
source: written
---

# fix(calendar): draft events in your time zone and language

[#13779](https://github.com/macro-inc/macro/pull/13779), merged 2026-12-04.

## Symptom

Command K's event draft read, showed and created its times in the device's
zone, not the person's time zone setting, so a weekly series drafted on a
device in another zone (or one reporting UTC) repeated at another hour once
daylight saving changed. An agent's event draft showed its times and zone in
the device's zone while saving the agent's. Command K's event draft was
English in every other language, and Ctrl/Cmd+Enter did nothing from its
time fields.

## Root cause

When the composer learned to start a new event in the person's zone
(#12769), Command K and the agent card kept their own defaults: Command K
sent `Intl.DateTimeFormat().resolvedOptions().timeZone` to extraction, on
submit and to its repeat rule, and the agent card formatted the tool's
instants on the device's clock with the device's zone as its model zone.
The agent's tool call itself sends the account's zone. When #13753
translated the composer's messages, Command K's draft kept its own English
labels and validation messages. The shared time input stopped every Enter's
propagation, modified or not, so the draft's Mod+Enter never reached it.

## Fix

Command K reads the person's zone (`useDefaultTimeZone`) and uses it for
extraction, display, the repeat rule and submission (`draftEventSchedule`);
the agent card rewrites the tool's instants as the same moments in the
tool's zone (else the person's), as the standalone composer does, and its
repeat rule reads its weekday from clock times already in that zone while
an edited rule's end date is still written there
(`clockInRecurrenceTimeZone`). Task extraction keeps the device's zone,
which its due dates are read in. Command
K's draft renders the composer's messages and checks its title, dates and
repeat rule with them (`draftEventProblem`). The time input commits on
Ctrl/Cmd+Enter and lets it bubble to the form, and the description takes
the key in its editor so Shift+Enter still adds a line.

## How it was found

Product review of Command K and agent event drafts.

## Prevention

`event-draft.browser.e2e.ts` in the universal-input suite drafts a New York
account on a device far east of it, walks the draft in German checking every
label, menu and message for English, and presses Ctrl/Cmd+Enter from the
title, description, start time and location, and Shift+Enter in the
description. `draft.browser.e2e.ts` in the calendar suite opens an agent's
New York draft far east of it and checks its time, zone, repeat and created
moment. Unit tests cover the schedule in New York, the daylight-saving gap,
the translated checks, an edited rule's end date in a zone the clock is
already in, and task extraction staying on the device's zone.

## Prior art

- [#12769](https://github.com/macro-inc/macro/pull/12769): the standalone composer started new events in the person's zone and applied a late zone; the sibling drafts were left out.
- [#11701](https://github.com/macro-inc/macro/pull/11701): moved both drafts' times onto the calendar's clock, the earlier pass over the same surfaces.
- [#13709](https://github.com/macro-inc/macro/pull/13709): a repeat rule's weekday is anchored in the event's zone; never mix zones between the rule and its dates.
- [#13695](https://github.com/macro-inc/macro/pull/13695) and [#13753](https://github.com/macro-inc/macro/pull/13753): the composer is translated as a whole, never one message at a time.
- [#5776](https://github.com/macro-inc/macro/pull/5776) and [#12487](https://github.com/macro-inc/macro/pull/12487): a field's own Enter handling swallowed the submit shortcut.

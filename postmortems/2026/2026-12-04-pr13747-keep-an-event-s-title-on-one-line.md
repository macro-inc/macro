---
pr: 13747
title: "fix(calendar): keep an event's title on one line"
date: 2026-12-04
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/composer/EventTitleInput.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTitle.tsx"
  - "apps/web/src/features/calendar/components/composer/title-input.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13747-keep-an-event-s-title-on-one-line.md"
severity: user-facing
source: written
---

# fix(calendar): keep an event's title on one line

[#13747](https://github.com/macro-inc/macro/pull/13747), merged 2026-12-04.

## Symptom

On a phone, Return in the event composer's title added a line break instead
of moving on. Shift+Enter did the same on desktop and in Cmd+K's event draft,
and the event was saved with the line break in its title.

## Root cause

The title is an auto-growing textarea. Its only guard against line breaks was
Kobalte's `submitOnEnter`, which handles a plain Enter keypress and nothing
else. The phone title turns that off (`submitOnEnter={false}`, since the
redesign in #11964) so that Return does not submit, and nothing took its
place. Shift+Enter, a pasted line break and a seeded title were never
handled, and neither the form nor the save path normalized the title.

## Fix

Both title fields cancel the `beforeinput` line break that Return or
Shift+Return would insert, skipping a composing input method's Return, and put
text typed or pasted with line breaks in at the caret with them as spaces
(`keepTitleOnOneLine`). Normalizing the field's whole value on each edit
instead would send the caret to its end. On touch, Return puts the keyboard
away, and the key is labelled Done (`enterkeyhint`). The composer's submit
values and Cmd+K's create send the title on one line (`singleLineTitle`: a
line break inside becomes a space, one at either end goes). An edited
event's untouched title is the exception: it is left as its calendar has it,
so that saving other fields never rewrites it.

## How it was found

A bug report from phone use. On dev, a title typed with Shift+Enter was saved
with its line break.

## Prevention

`composer.browser.e2e.ts` presses Shift+Enter, inserts text with line breaks
(at the end, then at the start, where the caret must stay), edits a title
imported with a line break and saves on desktop, and presses Return in the
phone title.
`create-calendar-event-form-controller.test.ts` checks that typed and seeded
titles are submitted on one line, with a line break at either end dropped,
and that an untouched edited title is kept.

## Prior art

- #12620 fix(search): reads the phone keyboard's Return from the `beforeinput`
  line break, which an input method's committing Return never inserts; the
  title follows the same rule.
- #7758 feat(projects): a one-line composer title whose Enter moves on instead
  of adding a line, the precedent for titles refusing line breaks.

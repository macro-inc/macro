---
pr: 1153
title: "fix(agents): stop the thinking level hiding the model name in the phone composer"
date: 2026-12-12
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/views/shared/model-trigger-content.tsx"
  - "apps/web/tests/ui/agent-composer/composer-layout.browser.e2e.ts"
  - "apps/web/tests/ui/agent-composer/fixture.tsx"
  - "postmortems/2026/2026-12-12-pr1153-stop-the-thinking-level-hiding-the-model-name-in-the-phone-composer.md"
severity: user-facing
source: written
---

# fix(agents): stop the thinking level hiding the model name in the phone composer

[#1153](https://github.com/macro-inc/macro-internal/pull/1153).

## Symptom

On a phone, once a thinking level was set on an agent session, the
composer's model button showed only the level ("Medium"), with the model's
icon drawn over it. The model name was gone. The expanded composer and
desktop showed both.

## Root cause

When the touch composer is idle (or the model card has focus), it drops to
one line. In that row the draft and the controls group were both `flex-1`,
so each got half. At 390 px that left the model button about 100 px. Inside
the shared trigger content, the icon and the model name sat in a `min-w-0`
wrapper while the thinking level was `shrink-0`. The name was the only item
that could give way, so it shrank to zero. The wrapper then shrank below the
16 px icon, and the icon spilled over the level.

## Fix

On a phone's one-line row (touch, below the `sm` breakpoint) the controls
group takes its content width (`flex-initial`). The draft takes the rest,
never less than the whole phone hint "Message Macro AI" (`min-w-[8.5rem]`).
The idle one-line composer is what people see each time they open a
conversation, so its hint has to stay readable. A first version gave the
draft 48 px, and the hint read "Mess…".

At 390 px the whole hint and the whole model name leave no room for the
thinking level or the caret, so that row leaves both out. The level stays
visible in the two-line composer and on the card. The pill and the card it
opens still make the button a control. The rule follows the window width,
not the room in the row, so every phone-sized touch window leaves both out,
even one wide enough to fit a truncated level.

Two attempts came first:

- **Letting the level truncate before the name.** The level had no basis
  of its own and took only the room the name left. On narrow desktop and
  tablet triggers it then shrank to a clipped letter.
- **Wrapping the level out of sight.** A wrapped level still kept the room
  flexbox gave it, which left an empty gap of up to about 30 px after the
  name on 402-414 px phones.

Leaving the level out gives that room back to the draft. Everywhere else the
level keeps main's `shrink-0`, and tablets keep main's row layout. In the
shared trigger, the icon wrapper is never narrower than its icon (`min-w-4`),
so a squeezed name can no longer pull the icon over the level on any
surface.

The result:

- 390 px: the hint and the name are whole.
- 360 px: the hint stays whole, and the name truncates after the icon.
- Desktop, tablets and the two-line composer: the button is as on main,
  except that the icon keeps its room when the name is squeezed.

## How it was found

Noticed while checking the agent transcript scroll fix on dev at phone size:
after the thinking level changed, the one-line composer showed only
"Medium" under an overlapping icon.

## Prevention

The agent-composer browser suite can now mount the real model selector with
a thinking level set, showing the composer's own phone hint. On touch it
mounts the floating bottom host, as the app shell does. Before that, the
phone composer never rendered in this suite.

The new tests cover:

- **Desktop:** the name, the level and the caret all show; the name and the
  level are whole and side by side.
- **Phone, one-line row at 390 and 412 px:** the hint and the name are
  whole, and the icon ends before the name. The level and the caret are left
  out, and the pill ends right after the name.
- **Phone, 360 px:** the hint is whole, and the name (truncated) still shows
  after the icon.
- **Tablet, one-line row:** the name, the level and the caret all show.

The tests compare fractional text widths, since an ellipsis shows for any
sub-pixel overflow. Both phone tests fail on the old code, and the desktop
and tablet tests pass on both. A dev build was checked at 390 and 360 px on
touch, in dark and light, and on desktop.

## Prior art

- [2026-12-03 pr13211](2026-12-03-pr13211-keep-send-on-screen-beside-a-long-model-name.md):
  the same trigger content and composer trailing group. A long model name
  pushed Send off screen, fixed by letting the group shrink and bounding the
  custom model label by the agent name's width. This fix keeps that bound
  and leaves the thinking level out of the phone row.
- [2026-12-04 pr13688](2026-12-04-pr13688-keep-a-scheduled-drafts-summary-visible-in-the-phone-composer.md):
  in a one-row phone header, the one truncatable item collapsed to nothing
  beside fixed ones. Set which item keeps its width instead of relying on
  truncation.
- [2026-10-30 pr9201](2026-10-30-pr9201-collapse-section-tabs-to-icons-in-narrow-splits.md):
  shrinkable tabs got clipped under a neighbour in narrow splits. The same
  lesson: give the narrow state an explicit priority.
- [2026-10-29 pr8988](2026-10-29-pr8988-keep-long-model-names-readable-in-pickers.md):
  the desktop trigger's width cap and full-name tooltip, unchanged here. The
  model name is the identity text to keep.

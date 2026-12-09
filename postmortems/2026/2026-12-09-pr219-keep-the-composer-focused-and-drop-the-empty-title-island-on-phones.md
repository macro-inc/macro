---
pr: 219
title: "fix(agents): keep the composer focused and drop the empty title island on phones"
date: 2026-12-09
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/Topbar.tsx"
severity: user-facing
source: written
---

# fix(agents): keep the composer focused and drop the empty title island on phones

[#219](https://github.com/macro-inc/macro-internal/pull/219).

## Symptom

On an iPhone, tapping the empty space at the bottom of an agent input (beside
the Agent/Chat/Code tabs on a new conversation, or between `+` and send in a
new conversation or a session) blurred the editor and dropped the keyboard. The same page showed an empty narrow pill beside Back.

## Root cause

The mode tabs render in `.composer-drawer`, a sibling below `ComposerSurface`
that CSS draws as the input's bottom edge. Only the surface routed presses to
`focusEditor`, which cancels the default on empty space and refocuses the
editor; a press on the drawer ran the browser default and moved focus away.
Inside the surface, `focusEditor` also skipped any target within
`[data-composer-controls]`, and that controls row is `flex-1`/`w-full`, so its
blank stretch between `+` and send (the only empty bottom space in a session's
input) fell through to the browser default too.
Separately, `Topbar` always wrapped its title in a div, so `TopBarTitle`'s
`has-[>:only-child:empty]:hidden` never matched on the untitled `new` page and
the touch title island rendered empty.

## Fix

The drawer gets the same `onPointerDown`/`onMouseDown={focusEditor}` handlers,
and `focusEditor` now lets only real controls (buttons, inputs, links, button,
combobox, tab and slider roles) take a press, not the rows that hold them.
`Topbar` renders `TopBarTitle` only when it has a title or title content.

## How it was found

User report with a screen recording and a screenshot; traced by reading the
composer and top bar code.

## Prevention

ChatComposer tests press the settings drawer's and the controls row's empty
space and a control inside, for a session and a new chat, on desktop, touch and
the phone layout. Empty-wrapper islands have no test (the touch header is a
view); the agents-view AGENTS.md already warns that placeholders render empty
islands.

## Prior art

- [#6342](https://github.com/macro-inc/macro/pull/6342): default touch behavior on composer padding overrode editor focus; fixed by `preventDefault` on those surfaces in `AgentInput`. Same class, a surface the guard missed.
- [#2910](https://github.com/macro-inc/macro/pull/2910): `useTouchOutsideToDismissKeyboard` blurs on touches outside the composer; the drawer is inside its container, so this fix stays compatible.
- [#10647](https://github.com/macro-inc/macro/pull/10647): swipe-down dismiss also blurs; composers opt out with `data-composer-scroll`.

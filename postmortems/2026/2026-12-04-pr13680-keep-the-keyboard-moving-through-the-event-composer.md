---
pr: 13680
title: "fix(calendar): keep the keyboard moving through the event composer"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/composer.tsx"
  - "apps/web/src/features/calendar/browser-test/draft.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/quick-access.ts"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDescriptionEditor.tsx"
  - "apps/web/src/features/calendar/utils/composer-focus.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep the keyboard moving through the event composer

[#13680](https://github.com/macro-inc/macro/pull/13680), merged 2026-12-04.

## Symptom

In the desktop event composer, Tab and Shift+Tab stayed inside Description and
Escape there dropped focus on the page with the composer still open. Opening a
folded group (the date, guests, or reminder/visibility summary) by Enter or a
click also left focus on the page, and a composer opened with `b` on an email
thread started on its dialog, so the first Tab went to Close.

## Root cause

The description is a Lexical editor: its tab indentation plugin claims Tab
and Shift+Tab, and `@lexical/rich-text` answers Escape by blurring the editor.
Each summary is a button that the group replaces when it opens, so the focused
element left the document. The `b` composer is a lazily loaded component in a
popover split; the dialog's open autofocus ran before it mounted, found no
field, and focused the dialog itself.

## Fix

The description claims Tab at critical priority without preventing the
default, so the browser moves focus as in any field, and on desktop takes an
Escape no editor menu claimed (a new `onUnclaimedEscape` on `MarkdownTextarea`)
to focus the next control in the composer form. Opening a group focuses its first
control. `EventComposerSplit` moves focus to the field marked `autofocus` when
it mounts while its popover's dialog still holds focus.

## How it was found

User report, reproduced in the backend-free composer fixture with the real
description editor.

## Prevention

`composer.browser.e2e.ts` walks Tab, Shift+Tab and Escape out of the real
description editor (and an Escape the mention search takes), Enter on the
date and guests summaries and a click on the reminder summary, and a popover
composer whose chunk arrives after its dialog opened. The fixture no longer
stubs `MarkdownTextarea`.

## Prior art

- #11657 let Escape in the old event form's description close the editor
  (`releaseEscape`); the current composer never adopted it, and Escape should
  now keep the keyboard in the composer.
- #5893 stopped Tab from adding a hovered guest in the same composer.
- #13307 and #13588 fixed focus that left a focused control or field for the
  page in Home and calendar Search.

---
pr: 12728
title: "fix(email): keep Mail's shortcuts working after a click in its sidebar"
date: 2026-12-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/views/email-saved-views.test.tsx"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
  - "apps/web/src/features/routine-suggestions/components/routine-suggestions-dialog.tsx"
  - "apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.test.tsx"
  - "apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.ts"
  - "apps/web/src/features/routine-suggestions/routine-suggestions.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep Mail's shortcuts working after a click in its sidebar

[#12728](https://github.com/macro-inc/macro/pull/12728), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

With Mail open, two controls in its sidebar left every Mail shortcut (`j`/`k`, `e`, `Enter`, `Cmd+K`) dead until the next click inside the list or thread:

- The Saved views `+` and the empty list's Create view each carried a hotkey scope of their own, cut off from every other scope and holding no commands. A click leaves focus on the button, and the Save view dialog hands focus back to it when it closes, so while it had focus no shortcut ran at all.
- Create view also starts a draft that replaces the empty state, taking the button with it. The Save view dialog returns focus to whatever had it when it opened, so on closing it had nothing to return to and focus fell to the page.
- The routine suggestions card opens its dialog from state, without a trigger. When the dialog closes, Kobalte has nowhere to return focus and it falls to the page. Focus entering the dialog had made the app-wide scope active (an open overlay mutes the keys beneath it), and focus falling to the page fires no focus event to undo that.

Every other control in the sidebar (section headers, folders, Accounts, the title, blank space, the reorder handle) already left the keys working, with or without the reading pane.

## Fix

- `email-view/views/email-saved-views.tsx`: drop the detached `create-saved-view` scope from Mail's two create buttons, so they sit in the split's scope like the rest of the sidebar. `Enter` on a focused button still stays with the button, since the list's `Enter` stands down for buttons. Create view hands focus to Mail's split before starting the draft (desktop only; keys don't run on touch), so the Save view dialog returns it there.
- `routine-suggestions/primitives/dialog-focus-return.ts`: the card remembers that it opened the dialog. Dismissed (Escape, the close button, the scrim), the dialog hands focus back to the card, so the keys go to the split the person clicked in, even when a quick tap never made that split the active one. After All routines or a picked routine, which open another view, it asks the split manager to focus the split that now shows it. The dialog component takes the handler as `onCloseAutoFocus`.
- Tests over the real hotkey engine and dialog: focus on either create button keeps a split key working, and Create view starts the draft with focus on the split; dismissing the suggestions dialog puts focus back on the card and its split's key works; leaving for a routine hands focus to the active split. All fail without the change.
- `docs/agent-guide/email.md`: one line on which keys survive those clicks.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/views/email-saved-views.test.tsx`
- `apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.test.tsx`

## Prior art

_not recorded_

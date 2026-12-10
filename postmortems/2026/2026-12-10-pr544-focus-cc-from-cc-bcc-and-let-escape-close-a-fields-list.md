---
pr: 544
title: "fix(universal-input): focus Cc from Cc/Bcc and let Escape close a field's list"
date: 2026-12-10
area: "universal-input"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/views/email-draft.tsx"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/tests/email-e2e/ways-elsewhere-create.spec.ts"
severity: user-facing
source: written
---

# fix(universal-input): focus Cc from Cc/Bcc and let Escape close a field's list

[#544](https://github.com/macro-inc/macro-internal/pull/544).

## Symptom

In Universal Input's email, three things went wrong:

- Clicking or tapping **Cc/Bcc** showed the Cc and Bcc rows with the cursor in no field.
- Escape in a recipient field with its suggestion list open closed the whole Command K composer.
- Opening Command K again brought the draft back with its Cc and Bcc rows beside a **Cc/Bcc** button that should have been hidden.

## Root cause

- **Focus:** the button's click only set `showCopies`, which unmounted the button itself, so focus fell to the page. Nothing focused the revealed row.
- **Escape:** `CommandComposerMenu` registers an Escape hotkey that runs with inputs focused. The hotkey manager runs at document capture, before the field's own keydown handler, and the hotkey dismissed Command K. It only made way for the Lexical editor's menus (`closeEditorMenu`), not a field's list.
- **Reopen:** the rows showed when `showCopies`, a value or an edited flag said so, but the button showed whenever `showCopies` was false. `showCopies` resets when the draft view remounts.

## Fix

- **Focus:** the button's click focuses the first row it reveals with `triggerFocusInput`, inside the click.
- **Reopen:** one `shown()` condition decides both the rows and the button, and the button shows only while a row is hidden.
- **Escape:** the composer's Escape hotkey returns false when the focused element's popup is open (`aria-haspopup` with `aria-expanded="true"`). The recipient field then closes its list and stops the key before the dialog's dismissable layer.

## How it was found

A dev walk of the Cc and Bcc fixes in Universal Input with its flag overridden locally.

## Prevention

`ways-elsewhere-create.spec.ts` asserts each of the following:

- The cursor lands in Cc after **Cc/Bcc**.
- Escape with Bcc's list open leaves Command K open, the field focused and its text kept.
- A reopened draft shows its rows without the button.

## Prior art

- [#481](https://github.com/macro-inc/macro-internal/pull/481) (`postmortems/2026/2026-12-09-pr481-focus-cc-input-when-expanding-cc-bcc-on-phones.md`): the mail composer's Cc/Bcc row focuses Cc with `triggerFocusInput`; Universal Input's own button never got it.
- [#479](https://github.com/macro-inc/macro-internal/pull/479) (`postmortems/2026/2026-12-09-pr479-hide-cc-and-bcc-buttons-in-reply-envelope-when-rows-are-open.md`): hid a reply's Cc and Bcc buttons while their rows are open, the rule applied here.
- [macro-inc/macro#9287](https://github.com/macro-inc/macro/pull/9287) (`postmortems/2026/2026-11-01-pr9287-focus-the-cc-and-bcc-fields-their-buttons-reveal.md`): a reveal button that unmounts without moving focus leaves typing going to app shortcuts.

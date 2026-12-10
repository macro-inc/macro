---
pr: 535
title: "fix(email-compose): open a saved forward folded with the cursor in its note"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts"
severity: user-facing
source: written
---

# fix(email-compose): open a saved forward folded with the cursor in its note

[#535](https://github.com/macro-inc/macro-internal/pull/535).

## Symptom

On a phone, opening a saved forward draft from its thread's Draft row showed the forwarded message spelled out in the body, although it had been folded when it was written, and put the cursor in the already-filled To field instead of the note. On desktop, a saved forward also opened unfolded, and reopening it with `f` or Forward focused To.

## Root cause

The fold and the focus each followed a rule written for one case.

- Fold: a reloaded draft started unfolded whenever its quote was appended. The reasoning was "that's how the composer looked when the draft was saved", which holds for a reply, whose quote the user chose to show. A forward appends its forwarded message folded, so a saved forward had never looked that way.
- Focus: the composer's mount effect sent every forward to To, which is right for a new forward with no recipients. #506 made only an undone send resume in its note, so a saved forward that took the keyboard (always on a phone, where the composer opens full screen) went to its filled To.

## Fix

- A reopened forward starts folded, both at mount and when another tab's restore reloads it. Replies keep their rule.
- A forward that already has recipients resumes at the end of its note when it takes the keyboard, as an undone send does. A forward with no recipients still starts in To. One rule covers the three places that focus a forward: the mount, Forward or `f` on a forward that is already open (the usual desktop case, since a saved draft is mounted with its thread), and the Retry of a failed load.

## How it was found

The #506 dev check on a phone viewport (gabtest2), screenshot 09: the saved forward opened from the Draft row was unfolded, with the cursor in To.

## Prevention

`reply-forward-kind.test.ts` opens a saved forward on a phone, and on desktop through Forward on the already-open forward, and expects:
- a forward, folded;
- the editor focused, with the caret at the end of the note.

Both cases fail on main. The desktop case fails on focus alone when only the Forward path is reverted.

## Prior art

- macro-inc/macro#8798 (`2026-10-30-pr8798-reopen-forwards-as-forwards-and-swap-quoted.md`): it restores a loaded draft's kind, and a reload must not count as the user changing it. The fold is now set after the kind is restored at mount.
- macro-inc/macro#12939 (`2026-12-02-pr12939-keep-the-composer-s-shape-while-a-saved-draft.md`): it added the focus helper used here and the hand-off to the editor once a saved draft loads.
- macro-inc/macro#13066 (`2026-12-02-pr13066-focus-a-phone-draft-s-recipients-after-retry.md`): on a phone with recipients set, To is a summary with no input. Focus on the note doesn't depend on To.
- macro-inc/macro#9280 (`2026-11-01-pr9280-send-forwards-with-nothing-typed-above-the-message.md`): recipients are a forward's content, so "has recipients" is how the composer tells a saved forward from a new one.
- #506 (`2026-12-10-pr506-reopen-an-undone-send-as-it-was-left.md`): an undone send reopens as it was left, at the end of the note. This applies the same resume to a saved forward.

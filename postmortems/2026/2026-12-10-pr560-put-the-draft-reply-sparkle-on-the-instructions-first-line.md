---
pr: 560
title: "fix(email-thread): put the Draft reply sparkle on the instruction's first line"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/components/draft-reply-input.tsx"
  - "apps/web/src/components/ui/components/TextField.tsx"
  - "apps/web/tests/functional/email-draft-reply.spec.ts"
severity: user-facing
source: written
---

# fix(email-thread): put the Draft reply sparkle on the instruction's first line

[#560](https://github.com/macro-inc/macro-internal/pull/560).

## Symptom

In the **Draft reply** row under an email thread, the placeholder "Tell Macro what to say, or press Enter to let it decide" sat higher than the violet sparkle icon to its left. The **Rewrite** row, which is the same component, did the same. Measured centres:
- single line, desktop and phone: the icon was 4 px below the text;
- on a phone, where the placeholder wraps: 10 px below its first line;
- a wrapped instruction: 30 px below its first line, centred on the whole block.

## Root cause

The row is `flex items-center`, so the 16 px icon is centred on the row. The row's height comes from the `embedded` `TextField.TextArea`, which has `min-h-10` (40 px) but `py-1.5` around 20 px lines. One line takes 32 px, so it sits at the top of its 40 px box, centred 4 px above the row's centre. When the text wraps, the box grows and the icon follows the middle of the block, not the first line.

## Fix

- The `embedded` variant gets `py-2.5`, so one line sits in the middle of its 40 px, on the same centre as the icon and the buttons. This row is the variant's only user.
- The icon is `self-start` with `mt-3`, the first line's centre minus half the icon, so it stays on the first line however far the text wraps.

## How it was found

Reported with a desktop screenshot in dark theme.

## Prevention

`tests/functional/email-draft-reply.spec.ts` opens the Draft reply and Rewrite rows on desktop and on a 390 px phone. It checks that the icon's centre is within 1 px of the instruction's first line, with the placeholder and with a two-line instruction. All four cases fail on main by 4 to 10 px.

## Prior art

- macro-inc/macro#14782: a label in an `items-center` row sat centred against multi-line content; fixed with `self-start` and an offset, with bounding-box checks on desktop and a phone viewport. Same cause and fix.
- macro-inc/macro#4016: a textarea placeholder sat off because of the textarea's own vertical padding. The alignment comes from the field's padding, not the row.

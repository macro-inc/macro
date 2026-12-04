---
pr: 5173
title: "fix(email): remove spurious inner scrollbar on email message bodies"
date: 2026-07-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailMessageBody.tsx"
severity: user-facing
source: backfilled
---

# fix(email): remove spurious inner scrollbar on email message bodies

[#5173](https://github.com/macro-inc/macro/pull/5173), merged 2026-07-24.

## Symptom

Some emails render with their own vertical scrollbar inside the message body, separate from the thread scroll.

The fit-to-width scaling effect in `EmailMessageBody.tsx` (added in #2146) sets `overflow: auto` on the shadow-DOM message wrapper whenever the content **doesn't** need to be zoomed down — i.e. on every normal-width email. That's usually invisible, but any hidden overflow inside the email turns it into a real scrollbar.

Trigger case: emails sent via Streak end with a tracking-pixel div styled `max-height: 1px` containing a hidden `ᐧ` character. The character's line box overflows the 1px-tall div, and with `overflow: auto` on the wrapper those ~15px of spill-over become scrollable overflow — the whole message grows a near-full-height scrollbar with a few pixels of scroll range.

## Root cause

_not recorded_

## Fix

Don't touch `overflow` when the content already fits the container. The wide-email zoom path is unchanged, and `overflow` is still reset before each re-measure (and by `clearScale`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

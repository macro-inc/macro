---
pr: 599
title: "fix(email): fit formatted mail to a phone instead of scrolling sideways"
date: 2026-12-10
area: "email"
crates:
  - "email-renderer"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-message/context/email-rendering-context.tsx"
  - "apps/web/src/features/email-message/primitives/email-message-body.ts"
  - "apps/web/src/features/email-message/rendering-adapter.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-thread-phone.spec.ts"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/email-body-containment-css.ts"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/tests/fixtures/phone-job-notification.json"
  - "packages/email-renderer/tests/fixtures/phone-newsletter.json"
  - "packages/email-renderer/tests/fixtures/phone-receipt.json"
  - "packages/email-renderer/tests/fixtures/phone-table-signature.json"
  - "packages/email-renderer/tests/rendering.pw.ts"
  - "packages/email-renderer/viewer/main.ts"
  - "postmortems/2026/2026-12-10-pr599-fit-formatted-mail-to-a-phone-instead-of-scrolling-sideways.md"
severity: user-facing
source: written
---

# fix(email): fit formatted mail to a phone instead of scrolling sideways

[#599](https://github.com/macro-inc/macro-internal/pull/599).

## Symptom

On a phone, designed HTML email (a notification built on a 600px table, a
signature laid out as a table, a newsletter with fixed widths) was wider than
the screen and had to be read by scrolling sideways as well as down. Plain-text
mail fit.

## Root cause

Since macro-inc/macro#6374 the renderer keeps designed email at its native size
and gives a body wider than its host `overflow-x: auto`. A 600px table, an
inline `min-width`, or a `white-space: nowrap` signature cell sets the body's
minimum width above a phone's 358px message pane, so the body itself scrolls
sideways. Nothing fitted wide mail to the pane on touch devices once the CSS
zoom was removed.

## Fix

The renderer has a `reflowWideContent` option, which the app turns on for
touch devices. When a body is wider than its host at its native size, the
renderer marks it, and the shadow stylesheet drops fixed table widths and
minimum widths, caps every box at its container, wraps no-wrap text, and
breaks words at the box edge (links anywhere). Sizes the sender already fitted
(percentage-width tables, a small `max-width`) are kept, and an image the
sanitizer left without a source shrinks to its alt text. Type keeps the
sender's size, mail that fits is untouched,
and anything still too wide falls back to the old inner scroll. Desktop keeps
the native layout.

## How it was found

A user report: formatted mail on an iPhone scrolled sideways, plain text did
not.

## Prevention

`rendering.pw.ts` (run by the browser email e2e workflow) mounts four phone
fixtures at 358px and fails if any is wider than its host or any text changes
size, or if the receipt splits a price, shrinks a full-width band or grows a
capped card. The phone e2e row STL-1002 opens each fixture as a delivered message on
Gmail and Outlook inboxes and fails if the body, a box around it, or the page
scrolls sideways.

## Prior art

- macro-inc/macro#2146 fit wide HTML to a phone with CSS zoom.
- macro-inc/macro#5890 floored that zoom at 0.7 and let the rest scroll,
  because unbounded zoom made text unreadable.
- macro-inc/macro#6374 removed the zoom, since shrunken text was the complaint;
  wide mail has scrolled sideways on phones since. This fix reflows instead of
  scaling, so text stays at its size.

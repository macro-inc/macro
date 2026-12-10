---
pr: 614
title: "fix(email): keep small cards at their own width when a phone reflows mail"
date: 2026-12-10
area: "email"
crates:
  - "email-renderer"
  - "web"
paths:
  - "apps/web/tests/email-e2e/states-thread-phone.spec.ts"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/email-body-containment-css.ts"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/tests/rendering.pw.ts"
  - "postmortems/2026/2026-12-10-pr614-keep-small-cards-at-their-own-width-when-a-phone-reflows-mail.md"
severity: user-facing
source: written
---

# fix(email): keep small cards at their own width when a phone reflows mail

[#614](https://github.com/macro-inc/macro-internal/pull/614).

## Symptom

On a phone, a small card or button in formatted mail (a receipt's 240px
"Track package" button) stretched to the full width of the message pane.
The mail itself fit the phone and did not scroll sideways.

## Root cause

#599's reflow keeps a sender's `max-width` only if it fits the host, and it
checked that against the host's width when it first ran. The app mounts a
message body while the thread's pane is still 0px wide, so the first reflow
saw a 0px host and kept no `max-width`. When the pane was laid out, the body
still overflowed at its native width, and a reflowed body is not re-marked
while it overflows, so the marks never changed.

## Fix

A pixel or percentage `max-width` is marked without reference to the host
and kept as `min(value, 100%)` in the reflow stylesheet, so a card narrower
than the pane keeps its width, a wider one is capped at its container, and
the mark is right whatever width the host had when it was made, including
when the pane is resized while the body is reflowed. Images, quotes and code
keep the cap every rendered email gives them, as on desktop.

## How it was found

The dev check of #599 on an iPhone-sized WebKit browser. The receipt's
button filled the pane, and a hook on the mark showed the host was 0px wide
when it was set.

## Prevention

`rendering.pw.ts` mounts the receipt fixture in a 0px host, widens it to
358px and fails unless the button is 240px. It also shrinks a 300px card
below its own width and fails if the body overflows, and checks that an image
keeps the usual image cap. A phone e2e for the receipt was tried and dropped:
in the suite's Chromium the thread's body mounts after the pane is laid out,
so it passed without the fix. The 0px mount was seen in WebKit on dev.

The phone e2e for STL-1002 flaked with "not in an email body": until a
message's HTML arrives the thread shows its plain text, which the test's
locator also matched, and `expect.poll` stops at the first error. It now
waits until the line is in the HTML body.

## Prior art

- #599 added the reflow and the `max-width` mark this fixes. Its renderer
  test mounted the host at its final width, which the app never does.
- macro-inc/macro#6374 removed the CSS zoom on phones, which is why wide mail
  is reflowed instead of scaled.

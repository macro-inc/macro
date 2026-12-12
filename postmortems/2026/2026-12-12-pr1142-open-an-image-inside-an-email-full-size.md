---
pr: 1142
title: "fix(email): open an image inside an email full size"
date: 2026-12-12
area: "email"
crates:
  - "apps/web"
  - "packages/email-renderer"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-message/core/inline-images.test.ts"
  - "apps/web/src/features/email-message/core/inline-images.ts"
  - "apps/web/src/features/email-message/primitives/email-message-body.test.ts"
  - "apps/web/src/features/email-message/primitives/email-message-body.ts"
  - "apps/web/src/features/email-message/primitives/open-inline-images.test.ts"
  - "apps/web/src/features/email-message/primitives/open-inline-images.ts"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "packages/email-renderer/src/browser/email-body-containment-css.ts"
severity: user-facing
source: written
---

# fix(email): open an image inside an email full size

[#1142](https://github.com/macro-inc/macro-internal/pull/1142).

## Symptom

An image the sender pasted into an email showed only at the size the email's
layout gave it. Clicking it did nothing, and it was not in the message's
attachment list, so the only way to see it full size or save it was to open
the email in Gmail.

## Root cause

Pasted images arrive as attachments the body shows through `cid:` sources.
The thread hides those attachments from its chips so signature logos stay out
of the list (`isShownInline`), and the body's image adapter only pointed each
`cid:` image at its stored copy. Nothing else in Mail offered the file: no
click or keyboard action on images in the body, and no chip.

## Fix

The body gives each image that comes from one of the message's attachments
button semantics (click, or Enter or Space once focused) and opens it through
the same path as that attachment's chip: the image viewer in a split, with its
Download, sharing the chip's guard against opening twice. The thread's Enter
and arrow keys treat a focused image like a focused button, and the image
keeps a visible focus ring. Images inside a link or an image map keep
following the link. The attachment list is unchanged, as in Gmail.

## How it was found

A user report.

## Prevention

`open-inline-images.test.ts` covers which images open (not linked, mapped,
unknown or remote ones), the keys, the busy state and teardown.
`email-message-body.test.ts` renders a body whose images are resolved the way
production resolves them and fails if clicking one no longer opens its
attachment, including when the opener runs after the sources are rewritten.
`thread-navigation.test.ts` fails if the thread's Enter replies instead of
leaving the key to a focused image in a body's shadow root.

## Prior art

- [macro-inc/macro-internal#603](https://github.com/macro-inc/macro-internal/pull/603)
  (`postmortems/2026/2026-12-10-pr603-leave-inline-signature-images-out-of-a-records-files.md`):
  the inline rule is mirrored server side as `shown_inline`; this fix leaves
  what counts as inline alone, so opening an inline image keeps it out of a
  record's Files.
- [macro-inc/macro#8035](https://github.com/macro-inc/macro/pull/8035)
  (`postmortems/2026/2026-10-14-pr8035-link-inline-images-when-forwarding-or-quoting.md`):
  `cid:` references resolve through the shared parsing in
  `email-message/core/inline-images.ts`, which the new matcher reuses.
- [macro-inc/macro#12200](https://github.com/macro-inc/macro/pull/12200)
  (`postmortems/2026/2026-12-02-pr12200-download-email-attachments-in-the-desktop-and.md`):
  downloads in the desktop and mobile apps only work through vetted paths;
  this fix adds no download of its own and uses the image viewer's.

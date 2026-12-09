---
pr: 341
title: "fix(markdown): keep uploaded pictures visible to screen readers"
date: 2026-12-09
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.native.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
severity: user-facing
source: written
---

# fix(markdown): keep uploaded pictures visible to screen readers

[#341](https://github.com/macro-inc/macro-internal/pull/341).

## Symptom

The email browser suite's "a picture inserted from the toolbar is sent inside the message" failed on main for Gmail and Outlook on every run after the change below: it found no image in the composer's body. The picture was there and showed; screen readers skipped it.

## Root cause

[macro-inc/macro#14597](https://github.com/macro-inc/macro/pull/14597) set `alt={props.alt}` on the `<img>` of `MarkdownImage`, the image of every editor (documents, chat, comments, the email composer), so GitHub images show their alt text. A picture uploaded from the toolbar, pasted or dropped is created with an empty alt, so it rendered `<img alt="">`, which marks an image as decorative: it has no `img` role and assistive tech leaves it out.

## Fix

The `<img>` takes the image's alt text only when it has some; without one it has no `alt` attribute, as before #14597, and is an image to assistive tech again. GitHub images keep their alt text.

## How it was found

The main-branch email browser suite (AC-028) and the failing run's Playwright trace, whose DOM snapshot showed the inserted `<img alt="" src="blob:…">`.

## Prevention

A `MarkdownImage` unit test now checks that an image with no alt text has the `img` role and that one with alt text is named by it. It fails without the fix and runs in PR CI, unlike the email browser suite, which runs only on main.

## Prior art

- [macro-inc/macro#12186](https://github.com/macro-inc/macro/pull/12186): `MarkdownImage` is shared by chat, documents and the email composer; a change there needs a check on every surface.
- [macro-inc/macro#11087](https://github.com/macro-inc/macro/pull/11087): added the email browser suite, which runs only on main, so a shared-component change can break it without a PR check noticing.

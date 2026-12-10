---
pr: 706
title: "fix(external-chat): send composer links to WhatsApp as text, not tags"
date: 2026-12-10
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/providers/whatsapp/formatting.test.ts"
  - "apps/web/src/features/external-chat/providers/whatsapp/formatting.ts"
  - "postmortems/2026/2026-12-10-pr706-send-composer-links-to-whatsapp-as-text-not-tags.md"
severity: user-facing
source: written
---

# fix(external-chat): send composer links to WhatsApp as text, not tags

[#706](https://github.com/macro-inc/macro-internal/pull/706).

## Symptom

A link pasted or typed into a WhatsApp chat's composer reached the recipient as a raw `<m-link>{"url":…,"text":…}</m-link>` tag instead of the URL.

## Root cause

The composer exports links through lexical-core's `LINK_XML` transformer as `<m-link>` tags, not Markdown links. `markdownToWhatsApp` (`providers/whatsapp/formatting.ts`) converted only `[text](url)` and `<url>` autolinks, so the tag passed through unchanged.

## Fix

`markdownToWhatsApp` matches `<m-link>` tags as the first alternative of its inline pattern. A tag becomes its URL when the link text is the URL, `text (url)` when the text differs, and its text when the user unlinked the URL. lexical-core's `parseLinks` was not reused because it drops the URL when the text differs.

## How it was found

User report.

## Prevention

`formatting.test.ts` covers the tag conversions and round-trips a link node through the composer's Markdown export (`ALL_TRANSFORMERS`) into `markdownToWhatsApp`. Any other composer tag that the WhatsApp composer can emit would still need its own conversion: `composerMentions` handles `<m-user-mention>`, and this fix handles `<m-link>`.

## Prior art

- [#13360](https://github.com/macro-inc/macro/pull/13360) `postmortems/2026/2026-12-03-pr13360-show-an-address-as-text-in-command-k-s-search-for.md`: a composer draft's `m-link` tag reached a consumer that did not understand it.
- [#477](https://github.com/macro-inc/macro/pull/477) `postmortems/2025/2025-12-08-pr477-add-parser-for-m-links-in-plaintext.md`: `markdownToPlainText` missed `m-link` and gained `parseLinks`.
- [#1784](https://github.com/macro-inc/macro/pull/1784) `postmortems/2026/2026-03-04-pr1784-chat-names-contain-raw-mention-data.md`: raw composer Markdown in chat titles showed mention markup; every new tag needs its own parser.
- [#2432](https://github.com/macro-inc/macro/pull/2432) `postmortems/2026/2026-04-20-pr2432-send-html-body-instead-of-raw-markdown-when.md`: an `m-image` tag reached outbound email because editor markup was sent as the body.

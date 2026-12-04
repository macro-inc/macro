---
pr: 13919
title: "fix(sdk): refuse a Markdown draft body passed as plain text"
date: 2026-12-04
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/email/draft.ts"
  - "packages/sdk/src/entities/email/namespace.test.ts"
severity: user-facing
source: written
---

# fix(sdk): refuse a Markdown draft body passed as plain text

## Symptom

An agent's email reached its recipient with raw Markdown: `**` around bold
phrases and a heading, and numbered steps as plain lines.

## Root cause

The agent's confirmed send failed (the lexical render answered 500 on a
Markdown list), so it saved the same body as a draft with `bodyText` and sent
the draft. A draft is sent exactly as saved, and `bodyText` is plain text, so
the Markdown went out unrendered. Nothing on the draft path refused it.

## Fix

`draftBody`, which builds the request for `email.createDraft` and
`EmailDraft.update`, throws when `bodyText` is the only body and carries
markup nobody types into a plain-text email (bold, Markdown links, heading
lines, code fences). The error names `bodyHtml` and `email.sendConfirmed`.
Lists and single asterisks still pass, since plain text uses them and reads
fine.

## How it was found

Production spans for `markdown_to_html` showed the lexical 500s on the
confirmed send minutes around the raw send; the draft's stored body held the
same raw markers.

## Prevention

Unit tests in `namespace.test.ts` refuse the failing body and keep plain text
with lists and Markdown beside an HTML body. The list render failure and a
Markdown body option for drafts are fixed in #13811 and #13836.

## Prior art

- [#6280](https://github.com/macro-inc/macro/pull/6280): rendered agent
  Markdown before immediate and confirmed sends, but not saved drafts.
- [#2432](https://github.com/macro-inc/macro/pull/2432): a composer body put in
  the plain-text field sent raw markup; body-field mapping on send recurs.
- [#13836](https://github.com/macro-inc/macro/pull/13836) (open): adds
  `bodyMarkdown` to drafts, rendered server side; Markdown passed as
  `bodyText` still went out raw, which this change refuses.
- [#13811](https://github.com/macro-inc/macro/pull/13811) (open): fixes the
  lexical 500 on Markdown lists that started the fallback.

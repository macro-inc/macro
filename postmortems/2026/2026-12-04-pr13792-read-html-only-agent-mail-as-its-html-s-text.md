---
pr: 13792
title: "fix(agent-mailbox): read HTML-only mail as its HTML's text, so agents get verification codes"
date: 2026-12-04
area: "agent-mailbox"
crates:
  - "agent_mailbox"
paths:
  - "crates/ai/teammates/agent_mailbox/AGENTS.md"
  - "crates/ai/teammates/agent_mailbox/core/src/arrivals.rs"
  - "crates/ai/teammates/agent_mailbox/core/src/models.rs"
  - "crates/ai/teammates/agent_mailbox/core/src/service.rs"
  - "crates/ai/teammates/agent_mailbox/core/src/service/test.rs"
  - "crates/ai/teammates/agent_mailbox/core/src/service/test/verification_mail.html"
severity: user-facing
source: written
---

# fix(agent-mailbox): read HTML-only mail as its HTML's text, so agents get verification codes

[#13792](https://github.com/macro-inc/macro/pull/13792), merged 2026-12-04.

## Symptom

An agent teammate signing up for a service on dev received the verification
email in its own mailbox, but reading it returned an empty body, so the agent
never saw the code and the sign-up stalled.

## Root cause

The provider returned the mail with an empty text part and all its content in
the HTML body (checked on the real message: text 0 bytes, HTML about 9 KB).
`MailMessage.html_body` is `serde(skip)` on the agent's routes by design, and
the read passed `text_body` through as is, so the agent got `""`. Nothing
turned HTML into text on the agent's path; the email product does this with
`email_utils::body_parsed`, but agent mail never went through it.

## Fix

`MailMessage::readable` fills a missing or blank text body with the HTML's
text through `email_utils::body_parsed` (bounded, links as footnotes), and
every provider read goes through it: the agent's read, the admins' read, an
arrival's index entry and a body fetched on first open. The index reads a body
stored blank again, so mail indexed before the fix heals. The spans record
`agent_mailbox.text_from_html`.

## How it was found

The agent's sign-up run stalled on dev. Traces showed the arrival, then reads
that returned 200 and the agent polling the list until it gave up; no span
recorded body sizes, so the provider's copy of the message was checked for
which parts it had.

## Prevention

Tests read a fixture shaped like a real verification email (empty text part,
centered nested tables, the code in a paragraph of its own) and assert the
code comes through as text with no markup. The `text_from_html` span field
shows how often mail needs the conversion.

## Prior art

- [#11595](https://github.com/macro-inc/macro/pull/11595) and
  [#11546](https://github.com/macro-inc/macro/pull/11546): HTML-to-text on
  untrusted mail must be bounded; this reuses that bounded conversion instead
  of a second converter.
- [#4647](https://github.com/macro-inc/macro/pull/4647): html2text could panic
  on odd HTML; the shared conversion is the one already hardened for it.

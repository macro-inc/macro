---
pr: 13850
title: "fix(agent_mailbox): refuse a received-mail webhook that names no readable mail"
date: 2026-12-04
area: "agent_mailbox"
crates:
  - "agent_mailbox"
paths:
  - "crates/ai/teammates/agent_mailbox/inbound/src/webhook.rs"
  - "crates/ai/teammates/agent_mailbox/inbound/src/webhook/test.rs"
  - "docs/design/agent-mailboxes.md"
  - "postmortems/2026/2026-12-04-pr13850-refuse-a-received-mail-webhook-that-names-no-readable-mail.md"
severity: user-facing
source: written
---

# fix(agent_mailbox): refuse a received-mail webhook that names no readable mail

[#13850](https://github.com/macro-inc/macro/pull/13850), merged 2026-12-04.

## Symptom

A signed `message.received` webhook without a usable mailbox or message id was answered 204 and its mail never recorded.

## Root cause

`notice` returned `None` both for other events and for a malformed received-mail event, and `None` mapped to `OtherEvent` (204).

## Fix

`notice` returns `Result<Option<MailNotice>, MalformedNotice>`; a malformed received-mail delivery is a 400, counted `malformed`, with a warning naming what was missing.

## How it was found

Code reading (an audit of the teammate backend).

## Prevention

`webhook/test.rs`: the notice parser's malformed cases, and a route test that a signed delivery with no message id is a 400 counted `malformed` and hands nothing on.

## Prior art

None found.

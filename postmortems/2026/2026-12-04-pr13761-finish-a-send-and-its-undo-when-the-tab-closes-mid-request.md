---
pr: 13761
title: "fix(email): finish a send and its Undo when the tab closes mid-request"
date: 2026-12-04
area: "email"
crates:
  - "email"
  - "graphql_email"
  - "docs"
paths:
  - "crates/email/email/core/src/service/send_attempt.rs"
  - "crates/graphql/graphql_email/AGENTS.md"
  - "crates/graphql/graphql_email/src/lib.rs"
  - "crates/graphql/graphql_email/src/mutation.rs"
  - "crates/graphql/graphql_email/src/mutation/test.rs"
  - "crates/graphql/graphql_email/src/send.rs"
  - "crates/graphql/graphql_email/src/send/test.rs"
  - "crates/graphql/graphql_email/src/test_support.rs"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13761-finish-a-send-and-its-undo-when-the-tab-closes-mid-request.md"
severity: user-facing
source: written
---

# fix(email): finish a send and its Undo when the tab closes mid-request

[#13761](https://github.com/macro-inc/macro/pull/13761), merged 2026-12-04.

## Symptom

An email sent just before closing Macro did not go out until Macro was opened
again on the same device. An Undo pressed just before closing could be lost
too, and the message then went out when its Undo window ended.

## Root cause

The `sendEmailAttempt` and `cancelEmailSend` resolvers awaited the email
service inline, on the request's own future. Closing the page cancels the
request, and the document storage service drops the request's future with
whatever it was awaiting. Admission is one Postgres transaction, so a drop
before its commit rolled the send back and left it in the device's outbox.
In production the service call takes a median of 148 ms (p90 212 ms), which
is the window in which closing the app lost the send. A dropped span ends
without an error, so the loss never showed as a failure. The service's spans
could not show it either: they re-recorded one `phase` field, and only its
first value, `authorization`, reached Datadog.

## Fix

Both resolvers run the service call through `run_on_own_task`, which spawns
it with the request's span and agent context and awaits it, so a dropped
request no longer cancels admission or Undo. Admission is serialized per
attempt id, so the next page's retry finds the admitted attempt instead of
sending again. Each phase of `send_email`, `cancel_email_send` and
`email_send_status` is now a child span, so a trace shows each phase's
duration, the phase it stopped in, and the phase that failed.

## How it was found

Diagnosed while reproducing a related delayed send on dev, where a send cut
off by closing the tab left nothing on the server. The resolver awaited
admission inside the request handler, and the document storage service was
measured earlier on dev to drop a handler when its client goes away behind the
load balancer, for both a closed connection and an HTTP/2 stream reset (none
of 10 aborted requests ran to their end; all 10 controls did). Production
`send_email` spans gave the size of the window. The client still has short
gaps of its own, a send that never leaves the device before it closes, which
this change cannot reach.

## Prevention

Resolver tests hold the service write open, drop the request the way a closed
tab does, and check that the write still finishes, for both send and cancel.
They fail on the inline resolvers. `crates/graphql/graphql_email/AGENTS.md` lists the
mutations that still run inline.

## Prior art

- #13381: the same fault for Trash, Spam, read state and draft deletes, fixed
  with `run_on_own_task` and the write-gate test reused here; send and Undo
  were left out.
- #10646: folder trash, restore and purge in the same service were cut off by
  a client disconnect and fixed by spawning the transactional work.
- #10311: a span field set up front and recorded again is exported twice and
  Datadog keeps the first value; the same reason `phase` always read
  `authorization`.

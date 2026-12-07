---
pr: 13757
title: "fix(suggestions): update For you when Mail deletes or sends a drafted reply"
date: 2026-12-04
area: "suggestions"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/suggestions/queries/suggestions-source.ts"
  - "apps/web/src/features/suggestions/core/suggestion.ts"
  - "apps/web/src/lib/queries/email/draft-lifecycle-events.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.ts"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "docs/agent-guide/home.md"
  - "docs/architecture/email.md"
severity: user-facing
source: written
---

# fix(suggestions): update For you when Mail deletes or sends a drafted reply

[#13757](https://github.com/macro-inc/macro/pull/13757), opened 2026-12-04.

## Symptom

With For you open beside Mail, deleting the reply a session drafted left its
For you card saying "A reply is drafted" until a reload. Sending that reply
left its suggestion open the same way. Opening the draft from For you in the
same split, deleting it and going Back showed the old card for up to five
minutes.

## Root cause

For you read its feed only after its own writes, every 10 s while a run or a
generation worked, and on mount when its copy was over five minutes old. The
server computes whether a linked draft is still unsent at read time
([#13724](https://github.com/macro-inc/macro/pull/13724)), but sends no push
for a deleted or sent draft, and nothing in the web app told For you about
Mail's changes. Mail already broadcast draft changes across tabs for open
composers, but For you didn't listen, the composer's queued delete didn't
publish, and nothing published a delivered send.

## Fix

For you listens to Mail's draft lifecycle changes. A deleted or sent draft
leaves the card that links it at once, then the feed is read; a delete still
queued behind an earlier write isn't read for. A delivered send is read once
more 10 s later if its suggestion is still open, because the server closes it
from the message-sent event about a second after delivery. For you also reads
its feed each time it opens. Mail marks deletes (`deleted`, plus `queued`),
the composer's queued delete publishes like its other deletes, and the outbox
publishes `sent` once per delivery, from the tab holding the send's lease.

## How it was found

The dev check of #13724: after deleting the drafted reply in Mail, the open
For you card still said "A reply is drafted" until a reload.

## Prevention

Unit tests on For you's feed source: a deleted draft leaves its card before
the read answers; a queued delete patches without a read; an unrelated draft
and a schedule change do nothing; an Undo of a send reads; a sent reply reads
once, and once more only while its suggestion is still open; For you reads on
every open with a fresh cache. The composer test pins that a delivered send
doesn't make it reread. The dispatcher test pins one delivery report per send.

## Prior art

- [#13724](https://github.com/macro-inc/macro/pull/13724): the server marks a deleted or sent draft as no longer unsent at read time; this makes an open For you read again when that changes.
- Pattern: a view that shows another surface's entity needs a signal from that surface, or a read when it opens; a server-side answer computed at read time only helps once something reads.

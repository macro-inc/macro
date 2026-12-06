---
pr: 14261
title: "fix(email): wait for the draft save before scheduling"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/optimistic.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: written
---

# fix(email): wait for the draft save before scheduling

## Symptom

Schedule send could report that the draft was unavailable while the browser
was still saving it. The draft stayed editable with its selected send time.

## Root cause

The strict GraphQL mutation queue returned a queued disposition for a draft
save behind another mutation. The head could still be running on the current
page or leased to a previous page during reload. Scheduling treated the
queued response as a failed prerequisite. The durable save later committed,
but the schedule request had already been abandoned.

## Fix

Keep the scheduling save attached to its queue entry while the runner is
advancing or recovering a lease from a departed page. Match the live caller
when the runner claims that write, even if the enqueue reply is still in
flight. Schedule with the committed draft identity and saved attachments.
If the queue is blocked, return the queued disposition and keep the selected
time in the composer.

## How it was found

The browser workflow recorded 25 attempts missing the success notice across
21 of 45 runs. Traces showed the failure notice, a later successful
`SaveEmailDraft`, and no request to schedule that draft.
([Gmail and Outlook](https://github.com/macro-inc/macro/actions/runs/47533233525),
[Outlook](https://github.com/macro-inc/macro/actions/runs/47588627527))
Local tracing showed that after a reload, the previous page still held the
`MarkEmailThreadSeen` lease. The new page was already recovering that lease
when the save returned as queued. It replayed the head and committed the save
after the composer had given up.

## Prevention

Queue tests cover active, deferred, and departed owners, outdated claim
probes, delayed enqueue acknowledgements, replacement, and cancellation. The
composer test checks that closing during a save leaves navigation alone when
scheduling completes. The browser spec checks the chosen time against the
stored schedule.

## Prior art

- [#10253](https://github.com/macro-inc/macro/pull/10253) separated draft
  sync failures from transient queue states and deferred replies whose
  target was still delivering.
- [#11126](https://github.com/macro-inc/macro/pull/11126) preserved an
  already-confirmed scheduling notice through thread reads. The current race
  occurs before the scheduling request.

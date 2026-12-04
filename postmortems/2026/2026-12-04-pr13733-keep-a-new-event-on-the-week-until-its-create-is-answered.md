---
pr: 13733
title: "fix(calendar): keep a new event on the week until its create is answered"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/universal-input/actions.ts"
severity: user-facing
source: written
---

# fix(calendar): keep a new event on the week until its create is answered

[#13733](https://github.com/macro-inc/macro/pull/13733).

## Symptom

With calendar reads on the local cache, a newly created event could leave the week for a few seconds and then come back, most visibly while another calendar write was out. A create could also fail silently. The queue dropped a create the server answered with a retryable error, and a create the queue had reported saved could be refused later with no message.

## Root cause

The cache engine swaps a new event's local copy for the server's copy in one step, so a cache read always shows one of them. A week read the server answers is different. A cache busy past the read deadline races the server, and a server read that began before the commit can land after it. Until the create commits, the server has no copy. Edits, deletes and answers to invites hold their optimistic patch over every week answer (`holdOccurrencePatch`, `withHeldPatches`). Creates had no such hold, so a server answer replaced the week without the new event.

`shouldRetryGraphqlMutation` retried only transport errors, so a calendar write the server marked retryable failed on its first answer. A create that the queue reported as queued never observed its later answer, unlike a queued delete, so a refusal reached no one.

## Fix

The create starts a hold when the queue accepts it (`holdShownEvent`). The hold keeps what each week shows of the event, under its local id or under the server's id once it lands, on any answer that lacks it. A newly arrived occurrence at the same time stands for the event, because the server's copy can arrive before the client knows its id. The server committing the create, or an `unknown` answer, releases the hold. A refusal or a failed call drops it and takes the local copy off every week.

Calendar creates and deletes, which observe their later answer, are retried twice when every error is marked retryable. A queued create now observes its answer. A refusal is recorded on `calendar.create_event.answer` and shown by the event editor and the universal input through `onRefused`.

## How it was found

A dev verification walk of the calendar's write fixes saw a new event vanish for a few seconds while another write was failing. A real-engine run of the create harness, polled after the answer, showed that the cache swaps the two copies with no gap. That ruled out the engine and pointed to server-answered week reads. A review of the first version found three further problems: the event could show twice before its server id was known, retries would have made edit failures silent, and a create refused after a cache host swap would have stayed on the week.

## Prevention

`cache-fallback.test.tsx` drives the real week query over a fake cache whose reads are refused, so the server answers them:

- A held new event stays on the week, and leaves at once when the hold is dropped.
- A server copy that arrives before its id is known shows the event once, including on a later stale answer.
- A create that is no longer out keeps nothing.

The first two fail without the hold and without the time match. `graphql-mutation-retry.test.ts` checks that creates and deletes retry twice and that edits, invite answers, guest invites and colors do not. `graphql/tests/mutations.test.ts` checks that a queued create receives the server's later refusal or commit.

## Prior art

- [#13573](https://github.com/macro-inc/macro/pull/13573) (`2026-12-04-pr13573-keep-a-deleted-event-off-the-week-while-the-delete-is-out.md`): the same gap for deletes and edits. A queued delete holds its patch until answered (released on committed, gone or unknown, dropped on refused), and the create's hold follows that rule.
- [#13684](https://github.com/macro-inc/macro/pull/13684): the same reread gap for answers to invites, closed with the same hold.
- [#13699](https://github.com/macro-inc/macro/pull/13699) and [#13708](https://github.com/macro-inc/macro/pull/13708): a failed write undoes only its own change and keeps later writes' holds. The create's drop removes only its local copy.
- [#13464](https://github.com/macro-inc/macro/pull/13464): says when the server refuses a queued delete. A queued create now does the same through `onRefused`.
- [#11717](https://github.com/macro-inc/macro/pull/11717): an earlier vanish of a just-created event, caused by an older cache range replacing a newer server answer. Different trigger, same read path.
- [#12100](https://github.com/macro-inc/macro/pull/12100): confirmed creates stay pending until a host reads their server id. That late id is why the hold recognizes the server's copy by its time.
- [#8786](https://github.com/macro-inc/macro/pull/8786): calendar writes settle at the provider's answer and refresh in the background. The hold is released at that answer, not when the refresh lands.

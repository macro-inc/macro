# Email Focus rollout

The Email Focus worker (`services/email_focus_service`) classifies mail for the
Focus tab of inboxes in the `enable-email-focus` rollout: an inbox is in while
its owner or a user it is linked to has the flag and has used Macro in the
last 7 days (had it open, or changed something themselves; work an agent
did for them does not count). So a secondary inbox follows the person whose
tab lists it, and an inbox whose owner and linked users are all outside the
rollout or away is not classified, backfilled or swept; it is backfilled when
one of them returns. `FOCUS_ACTIVE_DAYS` (7) sets the window. The rollout
widens in steps; each step goes on only while the numbers below hold.
They are on the **Email Focus rollout** Grafana dashboard
(`/d/email-focus-rollout`), and the rules in the `Email Focus` alert group fire
on them. The rules notify through GoAlert and never page: an alert means hold
the next step, not wake someone up.

## Where the numbers come from

The worker publishes CloudWatch custom metrics in `Macro/EmailFocus` (us-east-1),
dimension `Environment` = `prod` or `dev`, once a minute and once more when
it stops. Every counter goes out each minute, 0 when idle, so no data means
the worker is not publishing. A local worker only logs them. Calls cut off
because the worker is stopping are not counted as failures, and neither are due
date answers the harness rejected for citing text the thread lacks
(`DueDateRejected`, on the "Classifications and due dates" panel): the thread
gets no date, as it would from a failure. Each publish also logs
"focus usage this minute" with that minute's tokens and dollars. The metric
names, units and meanings are in `services/email_focus_service/src/metrics.rs`;
the thresholds are in `infra/stacks/observability/nixos/grafana-provisioning/email-focus.nix`.

Cost uses the prices in `ai_effective_pricing`, read once per model in the
background; a changed price is picked up when the worker restarts. Calls made
before a model's price is read, or while a failed read is retried, cost
nothing, so a due date model's first call each start is not counted. A model
with no stored price is logged ("no stored price") and its cost is not
counted.

## TypeSafe budget

TypeSafe allows 100,000 tokens and 80 requests a second, shared with the agent
services. The worker keeps its backfills and sweeps to 60,000 tokens a second,
every call counting at least 1,250 tokens so the request limit holds too
(`services/email_focus_service/src/outbound/token_budget.rs`). New mail never
waits on the budget, but what it spends is taken out of it, so a burst of new
mail makes the backfill wait instead. When Jev finds TypeSafe unavailable
after its own retries (a rate limit, overload, timeout, server error, or a
connection failure, which Jev reports the same way) the rate halves, at most
once per 30 seconds and down to 6,000, and climbs back a tenth each 30 seconds
without one. `ClassifierSlowDowns` counts the halvings and
`ClassifierBudgetWaitSeconds` how long background calls waited. The budget is
per worker process: running a second task doubles what the worker may spend.

At the full rate the worker classifies about 7 threads a second, so a rollout
step that enrolls N inboxes at once is backfilled in about N × 15 / 7 seconds
at the mean inbox (about 36 minutes per 1,000 inboxes) and longer when large
inboxes are among them; the backfill time numbers below rise during such a
step.

## Go/stop numbers

| Check | Go while | First look |
| --- | --- | --- |
| Cost per enrolled inbox per day | at most $0.03 | The Tokens panel: which of Jev and the due date grew. A backfill wave of newly enrolled inboxes raises it for a day. |
| Classifier unavailable or rejecting | under 1% of calls, hourly; the rules wait for 2 failures | Jev's API errors in the worker's `jev.evaluate` spans. Unavailable threads are retried by the next sweep. |
| Due dates failing | under 5% of asks, hourly; the rules wait for 2 failures | `email_focus.due_date` spans, and the agent harness's `universal_input/thread-due-date` errors and latency. The model's provider now and then holds an answer for seconds, so an ask with no answer within 4 s is sent once more (`DueDateRetries`); a failure says whether it timed out or found no connection. A failed ask stores the thread without a date. |
| Mail waiting to be classified (p95) | under 2 minutes | `email_focus.queue` spans' `event_age_ms`, the falling-behind check below, and classifier latency. |
| Sweep duration | under 30 minutes | The "focus sweep finished" log (`inboxes`, `inboxes_read_in_full`, `inboxes_read_partway`, `candidates`, `stopped_early`) and the `sweep` span; the stale-thread read below. Each inbox is read in full once a day, at a time spread over the day by its id, so every sweep reads about a twenty-fourth of them in full; a start doesn't change that. A sweep reads at most 40 pages per walk of an inbox; a read in full with more (`inboxes_read_partway`) goes on from there in the next sweep, after a walk of the inbox's recent mail, unless the worker restarted in between. |
| Sweep failures | 0 failed sweeps and 0 left-out inboxes in 2 hours | The "focus sweep failed" error log, and "focus sweep left out an inbox" or "focus sweep left part of an inbox" for an inbox whose threads could not be read (the sweep goes on to the others; `inboxes_failed` on "focus sweep finished"). |
| New inbox backfill time (p95) | under 15 minutes | `email_focus.backfill` spans: `candidates` per pass, and the classifier. Only inboxes that joined the rollout while the worker ran are timed; after a start, the inboxes `email_focus_inboxes` doesn't list as filled are filled again but not timed. |
| Stale-thread read (p95) | under 500 ms | MacroDB CPU and load on the Prod alerts dashboard; the read's plan for a large inbox; in database monitoring, the read's time and `shared_blks_read` per call by query signature. Each call reads one page (250 threads) of one phase, so the metric times pages, not inboxes. Most reads take only mail since the inbox's last read, less 2 hours; the reads are kept in `email_focus_inboxes`, so a start reads no inbox in full before its day is up. A page of threads with no current `email_thread_focus_checks` row (none yet in an inbox's first full read; a stale one after a rule bump) reads their received mail and is the slow tail; a page whose threads are all checked reads only the thread rows. |
| Worker restarts | at most 3 in 30 minutes | ECS stopped-task reasons for `email-focus-worker`, and the worker's last logs. A start counts only once the worker is up; a worker that fails earlier (configuration, database) shows only in ECS. A worker whose Kafka consumer held no partition for 5 minutes stops itself ("email focus consumer lost its group") so ECS replaces it; repeated, look at the brokers and the `email-focus` group. |
| Worker publishing | a sample in the last 30 minutes | No Email Focus metrics for 30 minutes: the worker is down, stuck or can't reach CloudWatch. ECS tasks and stopped-task reasons for `email-focus-worker`, then the worker's last logs for its metrics publisher. |
| Falling behind on new mail | the lowest lag sample in 10 minutes at most 1,000 events; warning above 1,000, critical above 10,000 or with no lag reported | [Falling behind on new mail](#falling-behind-on-new-mail). |
| Focus tab opened empty | under 5% of opens | PostHog, from the web app's Focus tab events. |

Traces: see "Email Focus live updates" in `docs/agent-guide/observability.md`.

## Falling behind on new mail

The check reads MSK's `SumOffsetLag` (`AWS/Kafka`) for the `email-focus`
consumer group on `macro.email`: how far the group's committed position is
behind the end of the topic, summed over its partitions. The worker commits
about once a second, so a worker that reads but cannot commit looks the same
as one that stopped reading. The value is the lowest sample CloudWatch
returns for the last 10 minutes, so it fires only when the worker never
caught up in that time. It stays near 0: from Nov 16 to Dec 1 2026, outside
the Nov 30 stall, the lowest 10-minute lag never passed 6, while bursts and
deploys raised single minutes to 22,780 and drained within minutes.
`macro.email` carries about 150 events a second, so 10,000 events are about
a minute of mail.

MSK reports a group's lag only while the group is stable or empty, so the
critical rule also fires when there has been no lag value for 10 minutes: the
group keeps rebalancing (a worker restarting or stuck joining; the restarts
check may fire too) or MSK stopped reporting. Over those 15 days its gaps
lasted 2 minutes at most, except from 22:28 to 22:50 UTC Nov 30, when lag
went missing for almost every group on the cluster (all but MSK's canary)
right after the Focus consumer stopped. Compare the other groups' lag on the
cluster before blaming the worker for a gap. A worker stopped on purpose for
more than 7 days loses the group's offsets and leaves the rule firing until
it runs again; silence it.

- Is the worker reading? A lag that climbs at about the topic's rate means
  the consumer has stopped reading or committing. The worker's
  `email_focus.queue` spans (one per new or sent message it hands to the
  classifier) stopping means it stopped reading; spans that go on while the
  lag climbs point at commits ("kafka commit error" in its logs). On Nov 30
  the consumer stopped at about 22:27 UTC without an error or a restart, MSK
  showed the lag rising about 10,000 events a minute from 23:32, and nothing
  noticed until the worker ran out of memory draining it hours later.
- A stopped consumer: restart the worker (a new ECS deployment of
  `email-focus-worker`). It resumes from the group's committed position, or
  from the newest event if the offsets expired (`Latest`), and, from the
  release with #12706, drains the backlog with bounded prefetch and memory.
  A falling lag shows it is catching up; watch the memory and the restarts
  check while it drains.
- Reading, but slower than the topic: new mail is classified at most 16
  threads at once per worker, and does not wait on the TypeSafe budget
  ([above](#typesafe-budget)), so slow or throttled classifier calls are
  what hold it back. A burst of mailbox connections fills `macro.email`
  through the email backfill; see [Kafka consumer
  lag](queues.md#kafka-consumer-lag) for producer bursts, hot partitions and
  the 7-day retention.
- Until the worker catches up, new mail waits to be classified, and the
  waiting check rises with it once the worker reads it.

## Database pool timeouts

"pool timed out while waiting for an open connection" in the worker's logs
means a query got no connection within 30 seconds. Most often the worker's own
MacroDB pool (`DB_MAX_CONNECTIONS` in
`services/email_focus_service/src/main.rs`) stayed full; a slow or refused new
connection to MacroDB counts against the same 30 seconds, so compare MacroDB's
connection count and errors at that time. New mail, backfills, the rollout
look and the hourly sweep share the pool. From 01:51 to 01:55 UTC
Dec 11 2026 a pool of 5 ran out when the sweep started during a backfill: 77
backfill threads failed and the sweep left out 3 inboxes, and the worker
recovered without a restart. Before raising the pool again, check MacroDB's
connection count against its `max_connections` and the connection alert in
`infra/stacks/monitoring/monitors/macrodb.ts`.

## Stopping the rollout

Lower the `enable-email-focus` rollout percentage in PostHog; the same flag
shows the tab. The worker evaluates the flag locally from definitions it
fetches from PostHog every 5 minutes (`feature_flags_outbound::posthog_local`),
so it keeps classifying a removed user's new mail, in their own inboxes and
those linked to them, for about 5 minutes,
as long as its polls succeed: a failed poll keeps the last definitions, for up
to an hour (below). A `feature_flags.definitions_poll` span after the change
shows the worker has it. An inbox someone still in the rollout also reads (its
owner, or another user it is linked to) goes on being classified after that.
Stored classifications stay.

If the worker can't fetch the definitions for an hour, or the flag gains a
condition it can't evaluate locally (a cohort, variants, an unknown field),
every user reads as unknown and nothing is classified: the backfill's
`EnrollmentUnknown` count rises and the worker logs the reason
(`feature_flags.definitions_poll` spans, "can't be evaluated locally").

## Checks that wait for expiry

A thread the stale read rules out gets a row in `email_thread_focus_checks`
and is not read again until its mail, signal or inbox state changes, the rule
version is bumped, the owner writes to one of its senders, or the check
expires (7 days plus up to 7 of jitter). When the owner sends, the worker
makes due the ruled-out checks of threads from the people written to
(`email_focus.owner_wrote` spans, "focus recheck failed" in its logs). These
miss a write and leave the thread until expiry: a recheck that fails, or that a
worker dies in the middle of (a stopping worker waits for its rechecks); a
stale read that began before the owner's mail was stored and records the
thread's first check after the recheck ran; and threads of a sender with more
than 500 messages in the inbox beyond the 500 read. A thread with more than
100 messages is judged from its latest message as the worker reads it and from
its senders (with more than 200 senders, from whether one of the owner's
recent recipients wrote in it, looked up at most 20,000 times a page beyond
the page's first such thread; a page ends before the first it can't afford,
and the next page starts at it). The worker reads a thread's
newest 1,000 messages, so one whose newest 1,000 are all drafts or trash
reads as empty, and a thread whose latest time is shared by more messages
than that also goes to the worker, which judges it itself.
Deleting a thread's check row makes the next sweep that covers it read it
again.

## Drafts written ahead of time

When the worker classifies new incoming mail as a Focus thread waiting on the
owner's reply, it also asks the email service to draft a reply ahead of time
(`outbound/ahead_drafts.rs`, span `email_focus.draft_ahead`), off the
classification path. It asks only for owners with `enable-email-draft-reply`,
which it evaluates locally from its own definitions poll, so that flag can
never stop Focus's reads; the email service then checks the owner's switch,
the daily cap and any draft in the thread. Four requests run at once and up to
64 wait; past that the worker drops one with a warning, and nothing retries.
Stopping it: lower `enable-email-draft-reply`, or turn the owner's switch off
in Settings → Email.

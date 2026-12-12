# Routines redesign

Status: proposed (2026-12-11). Nothing here is built yet; [Migration](#migration)
orders the work so each phase ships on its own.

## Why

Routines get a steady stream of bugs, and the fixes don't make the next one
less likely. In the two weeks to 2026-12-11 there were 12 `fix(routines)` pull
requests (merged or open) and about 30 bug reports. Production run records for the same 14 days
show the cost:

| Measure (prod, 2026-11-27 to 2026-12-11) | Value |
| --- | --- |
| Routine runs recorded (`action_execution_record`) | 221,316 |
| Failed runs | 47,515 (21%) |
| Failed because the owner's AI allowance ran out | 30,297 |
| Share of all failures caused by the 10 worst routines | 66% (31,433 runs) |
| Enabled routines that ran in the window and never succeeded | 79 (22 of them failed 10+ times) |
| Event runs skipped by an AI condition (`condition_not_met`), each a model call | 27,262 |
| Enabled routines | 1,123 of 1,492, from 385 owners |
| Code size with tests: `crates/ai/routines` / `apps/web/src/features/routines` | about 70k / 39k lines |

The fixes treat each report as a local bug. Most of them have the same few
causes, which are design choices, not slips. This doc lists the reports, names
those causes, and proposes a model that removes them.

## Bug history, 2026-11-27 to 2026-12-11

Sources: merged and open pull requests on both repositories, the bug-reports
channel, bug tasks, and production run records. Grouped by the cause in
[What goes wrong](#what-goes-wrong).

| Report | Fix | Cause |
| --- | --- | --- |
| A routine made from a shared template doesn't fire when its new owner is mentioned: the template's condition and instructions still name the author | [macro-internal#369](https://github.com/macro-inc/macro-internal/pull/369) | C1 identity |
| Steps post as the agent even when the routine is set to act as me | open task | C1 identity |
| A routine's agent-acting code steps start the owner's other routines | [macro-internal#762](https://github.com/macro-inc/macro-internal/pull/762) (open) | C1 identity, C4 loops |
| A routine's agent acts on someone else's change without asking | [macro-internal#683](https://github.com/macro-inc/macro-internal/pull/683) (open) | C1 identity |
| Agent, bot and routine changes never start routines | [macro#12505](https://github.com/macro-inc/macro/pull/12505) | C4 loops |
| Do labels a routine adds start other routines? (undecided) | none | C4 loops |
| Event routines fired through anyone-with-the-link access | [macro#13960](https://github.com/macro-inc/macro/pull/13960) | C1 identity |
| A routine watching two inboxes applies one inbox's condition to the other's mail (stored runs keep no inbox) | open task | C2 two pipelines |
| "Run now" runs, but the run is missing from the Runs view | none | C2 two pipelines |
| A run on an offline machine waits for a 504 instead of failing | [macro-internal#97](https://github.com/macro-inc/macro-internal/pull/97) (open) | C3 no health |
| Thousands of runs fail on the same deterministic error (bad property, missing pipeline, 128 MiB limit) and keep running | none | C3 no health |
| Runs past the AI allowance fail one by one, 30k in two weeks | none | C3 no health |
| An intake routine runs a full agent on every matching email, spends the allowance and builds nothing | none | C3 no health, C5 AI conditions |
| A reminder routine started an agent session but the owner was never notified | none | C3 no health |
| Editing a trigger's filter makes save fail with HTTP 400; the routine can't be saved or recreated | open task | C6 split validation |
| "Creating routine failing"; "failure creating the sub-routine during a live run" | none | C6 split validation |
| A NUL character in a routine is a 500 | [macro#12583](https://github.com/macro-inc/macro/pull/12583) | C6 split validation |
| A test sets a one-off trigger at a fixed time; the client checks it against the real clock, so every branch failed after that time | open task | C6 split validation |
| The Email labeled trigger offers labels from inboxes it doesn't watch | [macro-internal#1188](https://github.com/macro-inc/macro-internal/pull/1188) (open) | C6 split validation |
| A shared template's picked value doesn't reach the open instructions editor | [macro#13894](https://github.com/macro-inc/macro/pull/13894) | C7 client-side templates |
| The template page passed review but failed end to end on dev | [macro#13436](https://github.com/macro-inc/macro/pull/13436) follow-ups | C7 client-side templates |
| A refused run doesn't say which app it needs | [macro#12463](https://github.com/macro-inc/macro/pull/12463) | C3 no health |
| An agent refuses to create a routine in code mode until told in capitals | none | C8 surface area |
| Adding a step with AI takes a long time | none | C8 surface area |
| Picked items overflow the step card; tile colours differ between list and page; the phone header shows one character; the agent picker's search; "picked for you" text; Routines doesn't open from an agent session | [macro#12311](https://github.com/macro-inc/macro/pull/12311), [macro#12557](https://github.com/macro-inc/macro/pull/12557), [macro#12562](https://github.com/macro-inc/macro/pull/12562), tasks | UI polish |

## How it works today

A routine is a `scheduled_action` row: owner, name, `task` (the program:
code steps and at most one Ask AI step), and a trigger spread over
`trigger_type`, `schedule`, `timezone`, `event_filters`, `trigger_config`,
`event_activated_at` and `next_run_at`, with a CHECK constraint holding the
shapes together. Around it:

- **Time triggers.** `PgPollingDispatcher` polls rows whose `next_run_at` is
  due, claims one by a conditional UPDATE on the routine row (`claimed`,
  `claim_token`), runs it, and writes `action_execution_record`.
- **Event triggers.** `kafka_consumer` normalizes each Kafka record into an
  `IncomingEvent`, `admission.rs` decides which routines it concerns (loop
  guards, owner access, `AutomatedRunBudget`) and writes a
  `scheduled_action_event_run` row per routine. A dispatch worker claims
  pending rows, asks the AI condition (`YesNoClassifier`, which sees the event
  content and the condition text, not who owns the routine), and on yes runs
  the program and links an `action_execution_record`.
- **Run now** goes straight to execution and writes only an
  `action_execution_record`.
- **Execution.** `program_runner.rs` runs code steps in the harness and hands
  the Ask AI step to an agent session; `code_upgrade.rs` rewrites code that no
  longer type-checks against the current SDK.
- **Identity.** The owner is the routine's user. Writes are attributed to the
  owner's agent unless `dangerously_operate_as_user` is set (code steps only).
  Who a routine is *about* (the person whose mentions it handles, whose
  inbox it reads) is not modelled: it lives in English in the condition and
  instructions, in mention chips, in knob values and in event filter ids.
- **Templates.** The browser builds the new owner's routine from the template
  (`templateDraftFor`), rewriting mentions and knobs by string matching, and
  `activate_template` stores whatever configuration the browser sends.
- **Around the core:** AI drafting, suggestions and the catalog, sub-routines,
  code upgrades, usage metering, appearance, run visibility.

## What goes wrong

**C1. Identity is implicit.** Three different people hide in every routine:
the owner (whose budget and access), the actor (who the writes are attributed
to), and the subject (who the routine is about). Only the owner is a field.
The actor is a boolean that only code steps honour; the subject is prose. So
loop guards, attribution, access and templates each infer identity their own
way, and each inference has had a bug this fortnight.

**C2. Two pipelines, two ledgers.** Time runs are claimed on the routine row;
event runs on their own table; Run now on neither. Runs land in
`action_execution_record`, event runs also in `scheduled_action_event_run`,
with different states and fields. Anything that reads "the runs" (the Runs
view, the inbox of a run, failure counts) has to merge them, and misses some.

**C3. No health model.** A run's failure is recorded and forgotten. Nothing
counts consecutive failures, tells a permanent error from a transient one, or
pauses a broken routine; nothing holds runs while the AI allowance is spent.
The owner is not told. One misconfigured routine fails every few minutes for
weeks.

**C4. Loops are guarded by special cases.** Whether a change may start a
routine is decided from who made it (person, agent, bot, routine), with a list
of exceptions that keeps growing (#12505, #683, #762, routine-added labels).
Events don't carry what caused them, so a chain can't be followed or bounded
by depth.

**C5. AI conditions are the default filter.** A condition is an English
question answered by a model for every candidate event. It costs a model call
per event (27k skips in two weeks), can't be tested or previewed, can't see
whose routine it is, and silently absorbs bugs: a wrong condition looks like
"nothing happened".

**C6. Validation is split.** The browser validates drafts (against its own
clock and its own idea of valid filters), the server validates again on save
with different rules, and the drafting agent validates through
`macro.routines.check`. They disagree, and the user sees a raw 400.

**C7. Templates are built in the browser.** The server trusts the
configuration the client derived from the template. String rewriting in
TypeScript decides whether a routine is correct for its new owner, and nothing
on the server can check it.

**C8. Surface area.** About 110k lines for one feature, with drafting,
suggestions, catalog, templates, sub-routines, code upgrades and cascades each
adding rules to the same row and the same run path. Every new feature has to
remember every old rule (the `scheduled_action` AGENTS.md is mostly such
rules).

## First principles

A routine is "when **this** happens, if **this** holds, do **this**, for
**this** person". Each part should be one typed thing, decided by the server,
observable afterwards:

1. **Every run starts from an event.** A time trigger is an event source (a
   clock tick), Run now is an event (a manual start). One intake, one ledger.
2. **Every run has one record** with one state machine and a typed outcome,
   from admission to finish, including skips.
3. **Identity is data.** Owner, actor and subject are fields; text refers to
   them by name and is rendered at run time.
4. **Filters are typed and deterministic first.** An AI condition is an
   explicit, metered, optional last step.
5. **A routine has health.** Failures are classified; permanent ones pause it
   and tell the owner; budget exhaustion holds runs instead of failing them.
6. **Causation is carried, not inferred.** Every event says which run (if
   any) caused it; chains are bounded by depth and by owner.
7. **The server owns meaning.** Validation, template instantiation and
   preview are server operations the clients call; the browser renders.

## Proposed model

### Routine

```text
routine
  id, owner, name, description, appearance
  version                       -- bumps on every configuration change
  actor        enum { owner_agent, owner }     -- applies to every step
  subject      principal (default: owner)      -- who the routine is about
  variables    [{ name, type, value }]          -- typed, e.g. inbox, channel
  triggers     [Trigger]                        -- typed, 1..16
  guard        Guard?                           -- optional AI condition
  program      Program                          -- steps, unchanged
  state        enum { active, paused, held }
  paused_reason  { kind, message, run_id }?
  template_id, template_version
```

- Instructions and conditions refer to people and items through variables
  (`{{subject}}`, `{{inbox}}`), rendered when the run starts. "Act only when
  {{subject}} is mentioned" stays correct for whoever owns the routine.
  Mention chips the editor inserts become variable references when they name
  the owner.
- `actor` applies to every step, code and Ask AI alike, so "act as me" means
  the same thing everywhere.

### Triggers and intake

Every trigger is a typed event filter: event name, typed scope (channel ids,
inbox ids, label ids, document ids, property values), each checked against
the owner's access at save and at admission. Three sources feed one intake:

- **Clock.** A scheduler emits `routine.tick(routine_id, due_at)` events for
  due time triggers into the same intake (the row keeps only
  `next_due_at`). Cron and once become trigger kinds, not table shapes.
- **Domain events.** Kafka records, as today, normalized into an
  `IncomingEvent` that also carries `cause`: `{ actor, run_id?, depth }`.
- **Manual.** Run now and test runs enter as `routine.manual` events.

Admission writes one `routine_run` per (routine, event) with the routine
`version` and the matched trigger index, so dispatch never re-matches filters
(this fixes the two-inbox bug by construction).

### One run ledger

```text
routine_run
  id, routine_id, routine_version, trigger_index, event_ref, cause
  state    admitted -> skipped | queued -> running -> succeeded | failed | cancelled
  outcome  { kind, reason, retryable, message }
  steps    [{ step, state, started_at, finished_at, result_ref }]
  usage    { model_calls, cost }
  trace    traceparent
```

The Runs view, failure counts, notifications and usage read this one table.
`action_execution_record` and `scheduled_action_event_run` become views over
it during migration, then go.

### Guard

Typed filters decide almost everything. An AI condition stays available as a
`guard`: shown as an AI step on the routine page, priced in the run's usage,
answered with the routine's subject and variables in its prompt, and
previewable against recent events ("would have run on 3 of the last 20").

### Health

Each run's outcome has a class: `transient` (timeout, 5xx, machine offline:
retried with backoff), `permanent` (4xx from the SDK, type error, missing
item, memory limit), `budget` (AI allowance spent), `access` (owner lost
access or an app disconnected).

- `permanent` or `access` three times in a row pauses the routine with
  `paused_reason` and notifies the owner once, with the error and a fix link.
- `budget` sets `state = held`: new events are admitted as `skipped`
  (reason `held_budget`) without starting anything, and the routine resumes
  when the allowance returns. The owner is notified once per period.
- The routine list shows health (last success, failure streak, paused
  reason).

### Loops and causation

Every write a run makes carries its `run_id` (already true for attribution;
make it part of the published event). Admission applies one rule:

- An event caused by a run never starts the same routine.
- It may start another routine of the same owner only if that routine opts in
  (`accepts_routine_events`, default off), and only to depth 3.
- `AutomatedRunBudget` stays as the global brake.

This replaces the per-actor special cases of #12505, #683 and #762, and
answers the routine-added-labels question with a setting.

### Templates

A template is the routine's configuration with its variables marked
`shared` (kept), `activator` (set to the new owner's own) or `choice` (asked
for). The server instantiates it:

```text
POST /routine-templates/{id}/instantiate   { bindings }  -> RoutineDraft + problems
POST /routine-templates/{id}/activate      { bindings }  -> Routine
```

Because instructions and conditions reference variables, instantiation is a
substitution of typed values, never a search for the author's email in prose.
The browser shows the form and the problems the server returns.

### Validation

One server function, `check(configuration, owner, now)`, used by save,
activate, drafting and the client's live form (debounced). The browser keeps
only presentation checks. Errors are typed (`field`, `kind`, `message`) and
the UI shows them on the field; no raw 400 reaches a person.

### Surface area

Keep the feature set; narrow where each part plugs in:

- Drafting, suggestions and the catalog produce a routine configuration and
  call `check`; they don't touch storage or runs.
- Sub-routines are routines with a `parent_id`; pausing and deletion cascade
  through the same `state` field.
- Code upgrade is a run outcome (`permanent: needs_upgrade`) plus a job,
  not a second pause path.

## Migration

Each phase is shippable and reversible, and each removes a bug class.

1. **Health** (C3). Classify outcomes on the existing records; add the
   failure streak, auto-pause with notification, and budget hold. No schema
   change beyond `paused_reason` and a `held` flag. Biggest saving
   first: budget failures alone are 64% of failed runs.
2. **Run ledger** (C2). Add `routine_run`; write it alongside the two old
   tables; switch reads (Runs view, counts) to it; route Run now and clock
   ticks through admission; then stop writing the old tables.
3. **Identity** (C1). Add `actor` (backfilled from
   `dangerously_operate_as_user`, applied to Ask AI steps too) and `subject`;
   add variables and rendering; convert owner mentions in saved instructions
   and conditions to `{{subject}}` with a one-off backfill.
4. **Causation** (C4). Publish `cause` on events from runs; replace admission's
   actor list with the depth rule and the opt-in.
5. **Server templates and validation** (C6, C7). `instantiate`/`activate`
   endpoints; one `check`; the browser's `templateDraftFor` and draft
   validation shrink to rendering.
6. **Guard** (C5). Move AI conditions into the guard with preview and
   metering; offer typed filters first in the trigger builder.

## Out of scope

The program model (code steps plus one Ask AI step), the harness, and the
SDK surface agents use to write routines stay as they are.

## Open questions

- Is three consecutive permanent failures the right pause threshold, or
  should it be time-based (no success in 24 hours of trying)?
- Should `held` routines catch up on the events they skipped once the
  allowance returns, or only resume?
- Should routines of different owners in one team be able to chain (a team
  workflow), and if so, under whose budget?

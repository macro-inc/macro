# suggestions

## What it is

Suggestions: each person's feed of proactive suggestions (a prompt to run, a
note about specific items, or a routine suggestion), written and managed by
hidden generation sessions through `macro.suggestions.*` tools, and read and
acted on by the person. Served by the harness under the scheduler's gateway
prefix (`/scheduled-action/suggestions`); its OpenAPI is merged into the
scheduler's spec.

## How it works

- A generation session calls `review` (every suggestion, open or not, with
  their topics and the limits), then `nameTopic`, `suggest` (add, or update
  the suggestion with the same `dedupKey`), `rewrite` and `retire`. Only the person's open `suggestions` session in
  `suggestion_generation_session` (`GenerationSessions`), found from the
  request's code-mode invocation (`RequestSessions`), may call them; others
  get 403. Reading the feed with `?timezone=` counts the person in for
  nightly generations (`SuggestionAudience`).
- The feed (`GET /suggestions`) is `{ suggestions, done, counts, topics }`: open
  suggestions best first, then those done in the last day, most recently
  first (a finished run makes its suggestion done in the same write).
  `?limit` caps the open list and leaves `done` and `topics` out; `counts` (`open`,
  `running`, `failed`, `done`) counts every suggestion shown either way. Each
  carries its server-computed `status` (`open`, `running` while its latest run
  is unsettled, a restored suggestion's run still being cancelled included,
  `failed`, `done`; `closed` only in `review`, `SuggestionStatus::of`), its
  latest `run` as stored, and, while it is `done` or `failed`, its `result`
  (`result_of`: what its latest, finished run made over its session, never an
  earlier run's item; its failed run's session; or without a run what acting
  on it made; none while open, even after an old run settled).
  Reading it never calls a session or reads an item. A suggestion one of whose
  items can't be checked is left out and logged, never failing the feed. Each
  process keeps a person's flag for 60 s and counts them in at most once an
  hour per time zone (`Recent`).
- Topics: a suggestion belongs to at most one (`suggestion.topic_key`), which the
  generation session names (`PUT /suggestions/topics`: key, name and an
  optional reason, one line and the item that states it; the same key names it
  again, replacing both, at most 15 topics a generation) before a suggestion may
  carry its key. Suggesting a key again keeps its topic unless the new version
  names one, or null. Which topics
  there are and what belongs to them is the session's call alone: the brief
  makes them sections, areas of the person's work as they would name them
  (`area:security`, "Security"), a handful a feed and the same every night,
  never a sender, company, kind of work or one result. It writes no reason.
  Every section's key is `area:<area>`, which is all the web groups by: an
  earlier topic whose key isn't, even one named for an area
  (`work:security`), has each open row moved to its area's `area:` section,
  or to none, retiring that key. A routine
  suggestion has none. `review` and the feed return the topics of the
  open suggestions they list (`review`, of its closed ones too), in the order
  those first appear, each with how many are open; a topic is never deleted but with its person, so the key keeps its
  name when suggestions come back to it. The API still takes and returns a
  reason, which earlier generations wrote and the app doesn't show; it is left out, never reworded,
  when it may no longer hold or the person may not see what it says: once one
  of the topic's suggestions became done or resolved after the topic was last
  named (taking that back brings it back), and while the person can't open its
  source, the message it names was deleted, or either can't be checked.
- A suggestion may carry an `appearance` (`model_entity::EntityAppearance`,
  `suggestion.appearance`): the icon and colour its generation session picked,
  a Macro icon from the catalog and never an emoji (`check::appearance`).
  Suggesting the same `dedupKey` without one keeps the stored one. A read
  decodes it per row and drops one this version doesn't know (a newer icon
  or colour, after a rollback), so it never fails the feed. A routine
  suggestion has none of its own: the feed shows its drafted routine's.
- A reply suggestion carries `waitingSince` and `from` (the sender's name,
  never an address): its email thread's newest message, or its channel
  message, unless the person sent it, read when a session writes it
  (`ReplyWaits`, `outbound/reply_waits.rs`, wired in the harness; kept as it
  was when the item can't be read) and cleared when it is answered or resolved. Its draft
  carries `preview`, the first 300 characters of its plain text, read when it
  is attached.
- The person takes back a dismissal within five minutes
  (`POST /suggestions/{id}/restore`, lifecycle event `undo`), or marking done
  one they completed themself (opened, or a composer prompt; never a finished
  run or an answered reply, 409), within five minutes too: it is proposed
  again, and a run the dismissal cancelled stays cancelled, so a new one
  starts once that settles: until then it shows `running`, and accepting it
  answers 409 with it as it is. A routine suggestion isn't restored (409):
  its routine suggestion has no way back.
- The person stops a run without dismissing its suggestion
  (`POST /suggestions/{id}/stop`): its run moves to `cancelling` and its
  session is stopped, under the suggestion's row lock; the suggestion stays
  accepted, shows `running` until the run settles `cancelled`, then `open`
  with nothing made, to run again. Nothing under way is a 204 that changes
  nothing.
- The feed, `accept`, `dismiss`, `restore` and `stop` (`UserOnly`) serve the
  person and anyone acting for them: a code-mode credential is a Macro API
  token for the person, so it passes. The router labels the caller (`SuggestionCaller`, span
  field `suggestions.caller`): only the person's own session with no program's
  marks (no code-mode invocation, no code-execution header) is `user`; any
  other credential is `agent`. An agent whose signed invocation names a
  generation session not deleted (open, ended and being cleaned up, or
  abandoned), of either kind, gets 403 (`Generating`), since hidden sessions
  only manage the feed through their own tools. The harness refuses to start
  without validating requests' attribution. An agent accepting a background
  prompt suggestion only takes it on (the person runs it from the app);
  accepting a reply suggestion only takes it on, whoever does it; any other
  suggestion but a routine one becomes done either way.
- New since the last visit: the app sends `POST /suggestions/viewed` once the
  feed is on screen, which stores the time in `suggestion_feed_view` (one row
  per person; a time never goes back). The feed marks an open suggestion
  `isNew` when it is proposed and became proposed after that time (every
  proposed one before the first visit): one added or brought back is new, one
  rewritten keeps its mark. Only the feed sets `isNew`; anywhere else it is
  false. Generation sessions are refused, as for the feed.
- A generation session ends by having each suggestion it wrote checked against its
  cited items: its last programs call `macro.ai.structuredCompletion` (tool
  free) on the model `SuggestionService::with_checker_model` names, which sees only
  the suggestion and the items' text and lists what the items don't state; the
  session rewrites those suggestions. This lives in the brief (`domain/prompt.md`),
  not in code. The calls are the hidden session's, recorded non-billable.
- Code only validates (`domain/check.rs`), stores and logs. Ranking, wording and
  when a suggestion stops mattering are the session's call; a refused write answers
  `{ ok: false, problems }` the session can act on. Keep it that way: no
  reconciliation, auto-retire or scoring code here.
- The one exception is resolution by events (`domain/resolution.rs`, consumed
  by `inbound/kafka_consumer.rs`, group `suggestions-resolution`, run by the
  harness): the owner's own reply (`email.message_sent` on the thread, sent
  from the app or the suggestion's draft included, or `message.posted` in the
  item or in the suggestion's thread part, after the suggestion was created)
  makes the open reply suggestions it answers done (lifecycle event `answer`,
  `state_reason` empty; rows from before keep `replied`); other open
  suggestions are resolved with `state_reason` `deleted` (`document.deleted`/`purged`, `channel.deleted`,
  `message.deleted` for that part, `project.deleted`/`permanently_deleted`) or
  `access_lost` (`channel.participant_removed`, or a document's share
  permissions changing, then only for people `SuggestionAccess` now refuses). Keep
  it literal. No event covers email threads being deleted, an inbox being
  disconnected, or team membership; the feed's access filter and the next
  generation session cover those. Resolutions write no `suggestion_change`
  row (that log is for sessions), and a record that keeps failing is skipped.
- Every accepted write adds a `suggestion_change` row (old and new values and
  the session's reason). Changes are silent to the person.
- Reply drafts: a suggestions session may write a reply as the person
  (`macro.email.createDraft`, never sent) and attach it to an open entity
  suggestion with action `reply` (`PUT /suggestions/{id}/draft`, `suggestion.attachDraft`). The
  draft must be an unsent draft in one of the person's own inboxes (not a
  delegated one, the person's own other Macro account's included;
  `SuggestionDrafts`, read through the email domain's `EmailRepo` and its
  owner rule `is_own_inbox`), in an email thread the suggestion is about. The
  brief writes one only when the thread's inbox `isOwn()` (the inbox listing's
  `is_own`, the same rule), so it never writes a draft it can't attach. It is stored as the `suggestion_target` of
  role `draft` (the thread, with the draft as the part); a new one replaces
  it, logged as `rewritten` with `{"draft": ...}` before and after. While a
  suggestion has a draft, its `about` keeps the draft's thread. Opening the
  draft only takes the suggestion on; the sent draft makes it done through
  `email.message_sent` on that thread, like any reply. Deleting a draft publishes no event (`email.message_deleted` comes
  only from provider sync), so the link stays until a session replaces it:
  it is how a session knows the person deleted it. The feed alone marks each
  returned card's draft `unsent`, in one read of the person's own inboxes
  (`SuggestionDrafts::unsent_email_drafts`): false once it was deleted or
  sent, and the app then shows the card as one without a draft; absent when
  the read failed (`suggestions.drafts_unread` on the feed span).

## Start here

- `src/domain/service.rs`: the tools' rules (kind never changes, a dismissed
  suggestion needs a `reason` to come back, 30 open and 12 new per generation).
- `src/domain/topic.rs`, `src/domain/service/topics.rs`: topics.
- `src/outbound/pg_suggestion_repo.rs`: base row plus one child table per kind;
  limits are checked under a per-person advisory lock.

## Scope

- Owns: `suggestion`, `suggestion_topic`, `suggestion_prompt`, `suggestion_entity`,
  `suggestion_routine`, `suggestion_target`, `suggestion_run`,
  `suggestion_feed_view`, and its `suggestion_change` rows.
- Also: the vocabulary every generation's tools share (`GenerationTrigger`,
  `SessionKind`, `GenerationSession`) and the `GenerationSessions` and
  `SuggestionAudience` ports, which `crates/suggestion_generation` implements;
  the suggestions session's brief (`domain/prompt.md`, with a line per trigger:
  only onboarding's asks for speed), and `SuggestionApi::feed_changes`, what
  a suggestions session changed in the feed.
- Not here: generation runs and their sessions → `crates/suggestion_generation`;
  routine suggestions → `crates/scheduled_action`.

## Checks

- `cargo test -p suggestions` (live DB, `SQLX_OFFLINE` unset).
- After an API change: regenerate the scheduler's spec and clients (see the
  `add-sdk-endpoint` skill); SDK methods live in `packages/sdk/src/entities/suggestions`.

- Routine suggestions: every drafted ("smart") routine suggestion has exactly one,
  written with it by `macro.routines.suggest` through `crates/suggestions_db_utils`
  in one transaction; catalog picks never have one. One a replica on the
  previous release drafts during a deploy has none: every path that closes
  a routine suggestion tolerates a missing one. That suggestion follows the
  routine suggestion's state and moves only with it, through
  `RoutineSuggestionState::on` in `crates/scheduled_action`: `proposed` while
  open, then `dismissed`, `retired`, or `done` with the saved routine as
  `produced`. Dismissing it in the feed dismisses the routine suggestion
  through `RoutineSuggestions` (the harness's `RoutineCards`). The feed
  words each drafted routine through the same port as `kind.routine`:
  `sentence`, its first code step's sentence as parts with the knob values
  `picked` (else its description or name), and `when`, its first trigger in
  words, a one-off time in the feed's `timezone`. English, like the rest of
  the card. A failed read leaves `routine` out and counts
  `suggestions.routines_unread` on the feed's span. Accepting it is refused (400
  `RoutineNotAccepted`): the person saves its routine in the app, switched
  off until they turn it on, and that save is what makes it done. Suggestions
  sessions never add, rewrite or retire routine suggestions.

- Background runs: the person accepting a `prompt` suggestion with `runMode`
  `background` in the app (their own session, not a program: `Accept`'s
  `by_person`) starts a `suggestion_run` (`RunSessions`, wired in the harness): a
  hidden session of the person's, billed as their agent usage. Anyone acting
  for them (an agent) only takes the suggestion on (`accepted`, no run) for them to
  run. Accept carries the `updatedAt` the card showed; a run starts only if
  the suggestion is unchanged since and no run of it is unsettled (409 with
  it as it is now otherwise). Clicking Run is the approval:
  the run is told never to stop to ask or wait (`run_prompt`), and posts or
  sends only what the suggestion's `sends` says (shown on the card, approved by
  running it), or nothing. Its prompt starts with a mention chip for each
  item the suggestion is about (`domain/item_mentions.rs`), as the app's
  composer draft does, so the prompt's "attached" items can be read. The
  run row keeps the `sends` it started with; a run started with none gets a
  `no_send` scope where the harness mints its credential (`RunScopes`, read
  from that snapshot): every service refuses its sends and posts. While a
  run is unsettled, a rewrite of the suggestion's `prompt` or `sends` is
  refused (`{ ok: false }`, `Written::RunGoing`).
- Runs move only through the run state machine (`domain/run.rs`, one table of
  `(state, event) → (state, effect)`): `starting` → `running` ⇄ `waiting` →
  `finished` or `failed`, plus `stopping` (over its time: stop it, delete it
  after a 5 minute grace, end `failed`) and `cancelling` (its suggestion
  closed, or the person stopped it: end `cancelled`). A run gets 10 minutes to start, 10 minutes waiting
  (counted from when it began waiting) and 60 minutes in all. The state and
  when it was entered are stored, so the feed never asks a session. Every move
  compares and sets the state it read, under a 2 minute hold
  (`claimed_until`), so two processes never act on one run; its effect (read
  what it made, stop, delete) runs before it lands. A run is stored already
  held by the accept that starts it, so a dismissal while its session opens
  only cancels it, and the start stops what it opened (reading the run back
  when its answer was lost; a session that opens after its run settled or
  went is deleted); a missing session
  settles no stopping or cancelling run within its 10 minutes to start, since
  one may still open and take the prompt. A finished run makes an
  accepted suggestion done with the session and what it created as `produced`
  (each item once, at most 200; the harness reads every page of the session's
  activity); a failed run leaves it accepted, and accepting it again runs it
  again.
- A run reports what it did: `run_prompt` asks it to call
  `macro.suggestions.reportRun(line)` (`PUT /suggestions/runs/report`) just
  before its last message. The run is found from the request's code-mode
  invocation (`RequestSessions`) and must be the caller's own unsettled run
  (403 `NotARun` otherwise). The line is checked like a title (one plain line,
  at most 120 characters, no personal details; `{ ok: false, problems }`
  otherwise), stored on `suggestion_run.report`, a later one replacing it, and
  served as the feed's `run.report`. A run that never reports has none.
- Runs move from their sessions' lifecycle events (`inbound/run_consumer.rs`,
  group `suggestions-runs`, `macro.agent_session_lifecycle`: settled, waiting
  for input, command rejected, stopped, deleted) and from a reconcile sweep
  every 5 minutes in the harness (`SuggestionRuns::reconcile_runs`, at most 200
  runs, least recently checked first) that reads each unsettled run's session,
  for missed events and runs over their time. One run's error, or a row that
  doesn't decode (skipped, logged and marked checked so it doesn't hold the
  front), never stops the sweep. A finish takes
  the suggestion's row before the run's, as closing a suggestion does, so the
  two never deadlock. A run is never started twice: a prompt whose answer was lost
  (`RunStartError::Uncertain`) stays `starting` for its session to settle; only
  a definite refusal fails it at once. A session that can't be read is given
  up only past the run's time.
- Dismissing, retiring or resolving a suggestion moves its unsettled run to
  `cancelling` in the same write (`lifecycle::cancels_run`); dismiss and retire
  also stop its session at once, resolve leaves that to the sweep. A cancelled
  run that finishes never makes its suggestion done, even one restored and
  taken on again since; it records what it made. Accepting a reply
  suggestion (opening its thread or draft) only takes it on: it stays `open`
  in the feed until the person's reply makes it done (resolution, above), and
  accepting it again changes nothing. Accepting any other suggestion except a
  routine suggestion makes it done (`done` in the feed); accepting a done
  suggestion again changes nothing.
- Every state write follows the suggestion lifecycle table
  (`domain/lifecycle.rs`): the service asks it where an event moves a
  suggestion, and each SQL guard allows exactly its sources
  (`pg_suggestion_repo/test/lifecycle.rs` tries every write from every state
  against it). A routine suggestion is the exception: it moves with its
  routine suggestion (`RoutineSuggestionState::card`, above) through
  `suggestions_db_utils::move_routine_card` and `add_produced_routine`, which
  also move a retired one to dismissed, and a dismissed or retired one to
  done when the person saves its routine.

## Gotchas

- Gate every entry point on `enable-suggestions` (`SUGGESTIONS_FLAG`). Event resolution
  isn't gated: it only closes suggestions that already exist.
- Deleting a kind's row (for instance a routine suggestion cascading into
  `suggestion_routine`) deletes its suggestion by trigger; reads skip and log a row that
  doesn't decode instead of failing the person's whole feed.
- Texts are checked with `crates/shown_text`: items are named by target, never
  copied into words.

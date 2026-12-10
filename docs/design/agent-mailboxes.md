# Agent mailboxes

**Status:** v1. Every deployment needs `DEADSIMPLE_API_KEY`; there is no
switch to turn agent mailboxes off. Local stacks without a real key run the
fake vendor.

Each agent teammate (an agent account, `"User"."isAgent"`) gets an email inbox
and address of its own. The agent reads, sends and replies through routes and
SDK methods that act only on its own mailbox. In v1 the mailbox is hosted by
deadsimple.email, a mailbox-as-a-service provider, through its REST API. The
provider sits behind one provider-neutral port (`MailProvider`), so an
IMAP/SMTP-attached mailbox or a Macro-hosted one (`macro-hosted-email.md`) can
replace it later.

## Shape

```mermaid
flowchart LR
  A[agent: SDK, MCP code mode, starter-agent mailbox capability] -- agent's own credential --> R[/email/agent-mailbox/]
  T[authentication_service: agent created, removed or account deleted] -- mTLS gRPC --> I[email_service_rpc AgentMailboxes]
  O[team admin reads, after their admin check] -- mTLS gRPC, reads only --> I
  R --> S[AgentMailboxService]
  I --> S
  S --> P[(agent_mailboxes, agent_mailbox_sends, agent_mailbox_messages)]
  S -- one server key --> V[provider REST API]
```

| Piece | Where |
| --- | --- |
| Domain service, port, models | `crates/ai/teammates/agent_mailbox/core` |
| Provider adapter, Postgres | `crates/ai/teammates/agent_mailbox/outbound` |
| Routes and wire bodies | `crates/ai/teammates/agent_mailbox/inbound` (`src/wire.rs`; the internal gRPC API in `src/rpc.rs`, over `crates/clients/services/email_service_rpc`) |
| Host | `services/email_service` (`composition/agent_mailboxes.rs`) |
| Release callers | `services/authentication_service` (`outbound/agent_mailboxes.rs`): `team_agents` removal and account deletion |
| Read-only callers | `team_agents_outbound::email_service_mail`, for the admins of the agent's team: authentication_service's `/team_agents/{agent}/mailbox` routes, DSS's GraphQL `GraphqlUser.teamAgentMailbox` / `teamAgentMailMessage` and the harness's operator commands, which list the index (`ListIndexed`) and read a message's HTML from the provider only when asked; never makes a mailbox |
| Fake provider | `crates/testing/agent_mailbox_fake_vendor`, run by `xtask_local` on keyless stacks |
| Channel card snapshots | `crates/ai/teammates/agent_mailbox/core/src/snapshots.rs`, table `agent_mail_snapshots`: the agent's `POST /email/agent-mailbox/me/snapshots` stores a capped snapshot (subject, from, to, date, a 280-character excerpt, attachment count) read from its own mailbox; channel participants read it at `GET /email/agent-mailbox/snapshots/{snapshotId}` |

## Decisions

- **Made at creation.** Every agent teammate has its mailbox from its
  invite: team_agents asks email_service for it (`AgentMailboxes.Provision`
  over the internal gRPC API) beside the join and purchase,
  never failing the invite. email_service's reconciler (every 30 seconds)
  makes it for any seated agent still without one: a failed attempt, the
  provider account's mailbox cap, or an agent from before mailboxes were made
  at creation. A failure is recorded with its reason
  (`agent_mailbox_provisioning`: `mailbox_limit`, `provider_unavailable`,
  `rejected`, `key_refused`, `teammates_off`, `internal`) and retried from 30
  seconds to an hour apart; its team admins read where it stands from `AgentMailboxes.GetMailbox` (`ready` with the address,
  `pending`, or `failed` with the reason and the next try), and each attempt
  counts on `agent_mailbox.provisions` by outcome. The agent's own first call
  still makes it if nothing has. Only a seated agent teammate
  (`"User"."isAgent"` with a `team_agents` row) gets one (`403
  not_an_agent`), so a removed agent, whose account stays, can't get a new
  one. An agent whose creator has
  `enable-agent-teammates` off gets the same `403 not_an_agent`: the mailbox
  follows the agent teammates rollout, which fails closed (and so is off
  without `POSTHOG_API_KEY`). Release is never gated.
- **One row, one create key.** The agent's row is reserved first with a
  UUIDv7 create key, and every attempt creates under that key as the
  provider's idempotency key, so concurrent first calls make one mailbox. The
  provider's mailbox is recorded on the row as soon as it exists; the row is
  `ready` once the hourly cap is set. Any step that fails is finished by the
  agent's next call.
- **One server key.** A single provider key, server-only, reaches every
  mailbox. No per-mailbox keys are minted or stored, so nothing needs KMS.
  Confinement is Macro's: the caller selects its own row, a message id reaches
  the provider only under that row's mailbox path, and the service drops or
  refuses any message the provider reports in another mailbox.
- **Provider REST, not its MCP server.** The provider's MCP server takes an inbox
  id as a tool argument and also exposes forwarding and calendar invitations
  that would bypass Macro's send policy.
- **Sends go out at once, or queue.** An agent teammate sends and replies on
  its own, with no one's approval. Macro counts 10 sends an hour and 40 a day
  per mailbox; the provider holds the hourly cap too (its guardrail, set at
  create). A send within both caps goes out at once; one past either is
  queued and goes out later (see **Queued sends**), never refused. A send's
  provider key is derived from the mailbox's create key, the kind of send and
  the caller's key; Macro counts that key once, so a retry is free and the
  provider sends it once. A key first counted over a day ago (past the
  provider's replay window) is refused rather than risk a second send. The send and reply routes count as sends for a session
  scoped to sending nothing.
- **Send records.** One row per send key (`agent_mailbox_sends`): mailbox,
  key, time. No recipients, subjects or bodies. Rows older than two days are
  deleted as new sends are counted.
- **Names.** The local part is the agent's name, lowercased, words joined by
  `-`. A role name (`admin`, `postmaster`, `support`, the CA
  domain-validation addresses and the like) is never asked for as is: it gets
  a six-character suffix derived from the create key, and so does a taken
  address, once. A display name may use only letters, digits, spaces and
  `. - ' ( ) &`, and one that names Macro or an administrator (NFKC-folded) is
  left off.
- **Provider content is data.** Headers, the provider's prompt-injection score and
  any provider event never grant access or trigger an action.
- **No payment.** The provider offers per-call payment when a key is missing; the
  adapter treats `402` as not configured and never sends payment headers.

## Queued sends

- `POST /messages` and `POST /messages/{id}/reply` answer `200 {"status":
  "sent", "id", "threadId"}` when the provider took the send, and `202
  {"status": "queued", "id", "sendAt"}` when a cap is full. `sendAt` is the
  earliest time both caps fit: when enough sends counted in the last hour and
  the last 24 hours (`agent_mailbox_sends`) have left their windows. A `429`
  from the provider's own hourly cap queues the send too, until the oldest
  send Macro counted in the hour leaves it.
- A queued send is a row in `agent_mailbox_messages` with `send_state
  'queued'`, its `send_at`, the provider key it goes out under (`send_key`)
  and, for a reply, the provider message it answers (`reply_to`). Its id is
  `queued-<send_key>` until it is sent; then it takes the provider's id, `at`
  becomes the send time and `send_state` becomes `'sent'`. Sent mail carries
  its key too, so a retry with the same idempotency key answers the queued
  or sent send as it stands (a failed one answers `502 provider_rejected`).
- A mailbox holds at most 100 queued sends; past that a send is refused with
  `429 send_queue_full`: cancel one or wait for the queue to drain.
- The relay in email_service (`composition/agent_mailboxes.rs`, every two
  seconds, every replica) claims due rows with `FOR UPDATE SKIP LOCKED`,
  marking each `'sending'` with a five-minute lease on `send_at`, counts each
  again under its stored key (a retry counts once), and sends it under that
  key. A `'sending'` row whose lease ran out (its relay stopped) is claimed
  again and goes out under the same key, so the provider sends it once. Still limited, it waits until both caps
  fit, back in `'queued'`; a provider that could not take it goes back to
  `'queued'` and retries after `2^attempts` seconds (at most an hour); a provider that refused it, or a reply whose message is
  gone, marks it `'failed'` with a code in `send_error` (never content). Each
  send is its own `agent_mailbox.queued_send` span (`outcome`, `attempts`); a
  round with nothing due opens none. Mail goes out only for a seated agent
  with teammates on, as a send made now would.
- `DELETE /queued/{id}` cancels a queued send (`204`): it deletes only a
  `'queued'` row, so a send the relay is sending answers `409
  send_in_progress` and goes out; one no longer queued is `404`. `GET /caps` answers each cap's use (`used`, `limit`, `resetsAt`:
  when the oldest counted send leaves the window) and the queue's (`count`,
  `limit`), for the agent and the Mail pane. The index lists queued and
  failed sends with their `sendState` and `sendAt`.

## Release

- Removing an agent teammate (`team_agents` delete, and taking back an invite
  whose computer failed its first start) deletes its mailbox and all its mail,
  and removal finishes if email_service or the provider fails, with the
  failure logged on the `team_agents.release_mailbox` span. The reconciler
  then releases the mailbox of every agent no longer seated, every round
  until it succeeds (`agent_mailbox.reconcile_releases` counts them). A re-added
  teammate is a new account and gets a fresh mailbox.
- Deleting an account (`delete_user_data`) deletes its mailbox before the
  profile, and fails the deletion (to be retried) if that fails.
- The release deletes the provider mailbox first, then the row, so a failure
  leaves the row for a retry. It deletes the row only as it read it: a create
  that recorded its mailbox in between makes it read again and delete that
  too, and a create that finds the row gone deletes what it made.
- The release route's parameter is `user_id`, so request spans redact it.

## Mail arriving

```text
provider webhook (message.received, signed)
  -> email_service POST /email/agent-mailbox/webhooks/deadsimple
       verify HMAC over "<timestamp>.<body>" + 5-minute window
       read the message back (inbound, in that mailbox, injection verdict)
       screen in code -> one transaction:
         teammate_event mail.received (ids only) + the computer's wake request
         agent_mailbox_messages (index + dedupe + outbox), one row
  -> the agent's computer: GET /computers/agents/me/events (teammate_events)
       mail.received -> GET /email/agent-mailbox/arrivals?after=<eventId> catches up
  -> teammate mailbox capability: one turn per message, in the mail's trace
  -> relay (every 2 s): Kafka macro.agent_mail mail.received, for webhooks,
       event streams and the admins' live view
```

- **One account-wide webhook.** Registered once per environment (no inbox
  list, so it covers every mailbox and never meets the provider's 100-inbox
  cap). The URL is `EmailServiceUrl` followed by the route. See the runbook
  below.
- **A delivery is a hint.** Only the mailbox and message ids are read from its
  body (the provider's documented shapes differ); the message is read back
  through the mailbox's own path and must be inbound mail in that mailbox. A
  message the provider can't serve yet answers `503`, so it redelivers.
- **Screened in code, before any model.** Automated mail (`Auto-Submitted`
  other than `no`, `Precedence: bulk|list|junk`, `List-Id`, `List-Unsubscribe`,
  no-reply senders) is recorded and never published or woken; it is listed in
  the Mail pane. The one exception is mail the agent said it expects: before
  it waits for a site's mail (a sign-up's or sign-in's code, often from a
  no-reply sender on a subdomain), its code calls
  `POST /email/agent-mailbox/expectations` (`{ fromDomain, until }`, at most
  an hour, at most 10 open; `agent_mailbox_expectations`), and while that is
  open, automated mail from the domain or a subdomain wakes it like any
  other (`expectation_matched` on `agent_mailbox.mail_arrived`). Received mail the provider rates a high injection risk (or sends
  without a verdict, or with one the adapter does not know) is never silent:
  the agent hears of it and its computer wakes like any other, and the teammate's
  code (no model turn) DMs the owner that it was screened out and why, never
  what it says nor its id. Medium risk wakes the agent, whose guidance is to tell its
  owner rather than act on it.
- **A run woken by mail is held in code** (`agent/guards/mail-wake.ts`, a
  seatbelt rather than a sandbox: it reads tool calls for known shapes). It
  may tell the owner and reply in the waking mail's thread; it may not change
  the charter, identity, code or config, touch secrets or vault credentials,
  land or push, change schedules, post anywhere else, start calls, new email
  or other runs, sign up, click to pay or delete, work the desktop, or open
  the mail's own links (their host and path, hashed, ride on the wake's
  event). Macro's SDK stays open for reading; its writes (a send, a create,
  a share, a delete) are refused. A script can still write files, spawn a
  process or fetch on its own, and a site's front page opens even when the
  mail named it; the guard stops the plain ways and mistakes. One exception:
  mail Macro let through for an open expectation of the agent's own (its
  sign-up or sign-in skill registered `{ fromDomain, until }`; the arrival
  carries `expected`) may be finished with: the run may open that mail's
  links on the expected domain (or a subdomain) in its browser, enter its
  code and press the sign-up or confirm button. Paying, deleting, another
  domain's link, a raw request, a skill rerun and secrets stay refused.
  A new teammate capability that writes, posts, contacts someone or spends
  goes in the guard's `deniedFunctions` too.
- **No mail ends in silence.** Any other mail wakes the agent, whose guidance
  is to answer mail written to it. Its email sends and replies file receipts
  under the wake, like its chat posts and approval cards; a turn that sent no
  email and neither posted nor asked an approval card in the owner's DM ends
  with the teammate's code DMing the owner the agent's own last sentence on
  the message, its message id taken out (`mailbox.turn.told_owner`).
- **The agent hears of it in the same transaction.** Recording mail the agent
  hears of (a wake or a high risk) emits its `mail.received` teammate event
  (`crates/ai/teammates/teammate_events`, dedupe key `mail.received:<mailbox>:<message>`)
  first, which asks for the computer's wake (a hibernated one is restored),
  then writes the row; a repeat rolls both back. The event's head row lock is
  held to commit, so an agent's arrivals get event ids in commit order and
  its catch-up cursor never passes mail that commits late.
- **Outbox.** The row recording a message is its dedupe (the provider may
  redeliver for a day) and the relay's work: it publishes the Kafka
  `mail.received` (webhooks, event streams, the admins' live view) and marks
  the row once Kafka took it; a failed publish is retried with backoff. A
  message is claimed for five minutes, longer than a whole relay round.
- **One index of the mailbox.** The same table, `agent_mailbox_messages`, holds
  every message in the mailbox, so it is listed and opened without a provider
  call: received mail when the webhook records it, sent mail and replies when
  the agent sends them, and older mail from one walk of the provider's
  listing per mailbox (which never wakes anyone and never changes a row's
  wake). Rows live until the mailbox is released. Their content is untrusted
  mail, stored for display only and kept out of events, spans and wake text.
- **Catch-up is exact.** At start and for each `mail.received` server event,
  the agent reads the arrivals that woke it after its last cursor
  (`GET /email/agent-mailbox/arrivals`): exactly the messages `mail.received`
  names, never screened mail. Its event log replays what it didn't ack after a
  crash, an update or a hibernation, and it handles each message once, however
  many catch-ups find it.
- **One trace.** The webhook's span is stored with the row and its teammate
  event (and the wake request); the agent's `teammate.event.deliver` and the
  message's turn are its children, and so is the relay's span, which the Kafka
  record carries.
- **Rotation.** No second secret: register a new webhook (or rotate at the
  provider), then update Doppler; deliveries refused in between are redelivered
  by the provider for up to a day.

- **One walk per mailbox.** Mail the webhook never recorded (from before
  the webhook existed, or delivered while email_service could not take it)
  is indexed by a walker in email_service: every 30 seconds it claims a
  ready mailbox never walked (`agent_mailboxes.index_walked_at` null, held
  for five minutes by `index_walk_after`), reads every page of its provider
  listing (at most 20, with a warning past that) and marks it walked. A
  failed walk is retried once its claim runs out; a mailbox the provider no
  longer has is logged as an error and marked walked, so it is not retried
  forever. A new mailbox is walked
  once too, which catches mail that arrived before its row was ready.

## Live updates for team admins

```text
agent_mailbox service (email_service), after an index write commits
  -> Kafka macro.agent_mail mail.changed {recipientUserId, messageIds}
       (best effort: a failed publish is logged, never retried, never fails the write)
  -> every DSS process: one ungrouped consumer from latest (agent_mail_realtime)
       -> per-agent broadcast (mail.received counts as a hint too)
  -> GraphQL subscription teamAgentMailUpdates(agentId) per admin
       re-read each id as that admin (team_agents oversight, mail_entry)
       -> TeamAgentMailMessage, or GraphqlCacheDeletion for one gone
```

- **Ids only, re-read as the viewer.** A hint names the agent and the
  messages whose index entries were created, changed or removed: a send, a
  queued send claimed (sending), sent (its queued id and its provider id),
  put off, failed or cancelled, a received message of any disposition
  (automated mail included), a page of the walk, a body fetched on first
  open. The subscription reads each id through the same admin-checked
  oversight read as `teamAgentMailMessage`; nothing in the hint is shown.
- **For the web app only.** `mail.changed` reaches no agent webhook or SSE
  stream (its declared access is internal), and the published webhook schema
  (`AgentMailPublicEvent`) leaves it out.
- **No replay.** A client subscribes first, then reads the mailbox, and reads
  it again after every resubscribe. A subscriber who falls behind, or whose
  read fails, gets a retryable `UNAVAILABLE` and the stream ends; one who can
  no longer see the mailbox gets `NOT_FOUND`.
- **Traced.** Each delivery is a `team_agent_mail.realtime.deliver` span with
  the masked agent id and counts, linked to the
  `agent_mailbox.mail_changed.publish` span of the write.

## Webhook

The webhook always delivers; there is no switch. One provider account (and
its one key) serves every environment, so each environment has its own
account-wide webhook to its own email_service, and each is told of every
environment's mail. A delivery for a mailbox an environment does not have is
acknowledged (`204`, so it never counts toward the provider turning the
webhook off) and dropped before anything reads it, with a debug log; every
delivery is counted on `agent_mailbox.webhook.deliveries` by `outcome`
(`unknown_mailbox` for these). An environment only reads mailboxes in its
own database. A signed `message.received` that names no mailbox or no valid
message id is refused (`400`, counted `malformed`, with a warning naming
what was missing), never acknowledged as if it were another event.

At every startup in dev and prod, email_service makes sure its webhook
delivers (`ensure_webhook`, span `agent_mailbox.ensure_webhook`): it turns
the webhook back on if the provider turned it off, and fails to start when
the webhook is missing or not account-wide. A provider it can't reach never
stops it starting: the check fails with an error and is tried again every
minute until it succeeds. So once an environment's webhook is registered, a deploy is
all it needs. A local stack skips it: the provider can't reach a local URL,
and the fake vendor registers its own webhook to the stack.

Registering is done once per environment, since only the answer that creates
a webhook shows its signing secret:

1. Run `tooling/scripts/register-deadsimple-webhook.sh <dev|prod> [--yes] [--json]`
   with an authenticated Doppler CLI. The command loads the provider key from
   `email-service` in the selected config (`dev` or `prd`) and uses that
   deployment's email service URL. It requires the canonical Doppler API
   with TLS verification and checks the project and config reported in the
   credential response. Production requires terminal confirmation or
   explicit `--yes`. Refusal exits with status 3.
2. Read the webhook result on stdout. A newly created webhook includes its
   one-time signing secret. A rerun reports the existing webhook and
   reactivates deliveries if they were off. `--json` emits one object with
   `webhook_id`, `url`, and `status` (`created`, `delivering`, or
   `turned_back_on`). It includes `signing_secret` only on creation.
3. Put the secret in Doppler `email-service` (`dev` or `prd`) as
   `DEADSIMPLE_WEBHOOK_SECRET`, never anywhere else. email_service fails to
   start without it.

The provider turns a webhook off after a run of failed deliveries (any
non-`2xx`, a `404` included); the next startup turns it back on. Mail it
failed to deliver stays in the inboxes; the walk indexes what predates a
mailbox's walk, and it wakes no one. A lost secret means deleting the
webhook in the provider and registering again.

## Configuration

| Variable | Where | Meaning |
| --- | --- | --- |
| `DEADSIMPLE_API_KEY` | Doppler `email-service` (required, `dev` and `prd`) | The provider key; startup fails without it. A key the provider refuses answers `500` and is logged. Local stacks get the fake vendor's key as a boot placeholder. |
| `DEADSIMPLE_WEBHOOK_SECRET` | Doppler `email-service` (required, `dev` and `prd`) | The webhook's signing secret, from the registration script. Local stacks use the fake vendor's, which signs their deliveries; a real secret there would refuse them. |
| `OVERRIDE_DEAD_SIMPLE_API_URL` | process env | Points the adapter at the fake provider locally. |

Send caps are constants in `crates/ai/teammates/agent_mailbox/core/src/service.rs`:
`SENDS_PER_HOUR` (10, also the provider's guardrail), `SENDS_PER_DAY` (40)
and `MAX_QUEUED_SENDS` (100).

A deployment whose provider URL is not the provider's real API reports
`vendorMode: "fake"` and the notice "fake vendor, not live" on every mailbox.

## Known limits

- A create the provider accepted but Macro failed to record (the database
  failed in between) is found again by the next call only within the
  provider's 24-hour replay window, and a release before that call leaves it
  at the provider.
- The replayed create carries the agent's current name; if the agent was
  renamed in between and the provider refuses a changed replay, the next
  calls fail until the row is deleted. If the name and its one suffixed form
  are both taken, creating fails the same way.
- A request already past authorization while its agent is removed can make a
  new mailbox between the release and the seat's removal; nothing deletes it.
- A create that finds its row released and then fails to delete what it made
  leaves that provider mailbox behind.
- Restarting the local fake vendor forgets its mailboxes while the rows stay;
  release the agent's mailbox (or reset the stack) to get a new one.
- The first `GET` makes the mailbox, also in sessions scoped to make no
  changes; it is idempotent and only ever the agent's own.
- Account deletion waits on email_service: with a recorded mailbox and a
  provider that refuses the key, it fails until the key works again.
- A queued send reaches the provider only under the key it was queued with;
  one waiting more than a day after its key was first counted (a send the
  provider's own cap refused, then held up longer) fails as `key_expired`
  rather than risk a second send.
- Outbound mail a pod from before queued sends indexed during the rollout has
  no `send_state`.
- One server key can reach every agent's mailbox, so a bug in the service's
  confinement is not backstopped by the provider.

## Follow-ups

- A Macro inbox view of an agent's mailbox and human access to it.
- Attaching the mailbox through IMAP/SMTP once that provider lands, and
  bring-your-own-domain hosting.
- Attachments, and native AI tools for direct-tool hosts.
- Production use needs the provider's written permission to provision mailboxes
  for customers and a Macro-owned sending domain.

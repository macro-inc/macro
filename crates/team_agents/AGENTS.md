# team_agents

## What it is

Agent teammates: AI members of a team, each a real Macro account with its own
Macro computer and workspace repository, behind the `enable-agent-teammates`
PostHog flag. Served at `/team_agents` in authentication_service, except the
browser network routes (`inbound::browser_network_router`), which
agent_harness_service serves with the proxy pool, and the People routes
(`inbound::people_router`), which it serves beside the computers' screens. Both build
`outbound/agent_addresses.rs`, the computer-facing addresses
(`EnrollmentEnvironment`) that enrollments carry and the browser bypasses.

## How it works

`POST /team_agents` (team admin, own credential) → flag check (fails closed) →
`validate` parses the request into a `TeamAgentInvite` (`AgentName`,
hosted_runtimes' `PurchaseKey`, profile and avatar checks), so a bad field is a
400 before anything is created →
account rows + `team_agents` row in one transaction (`"User"."isAgent"`, a
placeholder `@agents.macro.invalid` address, no sign-in; never shown: the
name reads serve its mailbox address as `email`, or none) →
`TeamService::add_team_agent` (included seat, no Stripe change) → workspace
repo on agent_git (served by agent_harness_service) → `ComputerService::purchase_for_agent`, the normal
per-computer purchase with the computer linked to the agent
(`hosted_runtime.agent_user_id`); the computer is free, so nothing is
charged. The agent's email mailbox is made beside the join
and purchase (`AgentMailboxes::provision`, email_service's internal `PUT`):
a failure is logged on `team_agents.invite.mailbox`, never fails the invite,
and email_service's reconciler retries it; the team admins' mailbox read
carries where it stands (`TeamAgentMailbox.setup`) for the Mail pane. A failure before the purchase completes undoes the repo, membership
and account, newest first. If the keys or repo can't be released, the undo
stops and keeps the account (whose deletion would cascade the rows naming
them), so the agent stays listed and removing it finishes. The computer is handed the agent's credentials
when macrod connects, so that undo also revokes the agent's keys and
mailbox, and `issue_enrollment` issues nothing to a released computer (and
revokes the key it issued and deletes the repository again as the agent was removed). If
the computer then fails its first start twice (its agent's online report
counts, see below), hosted_runtimes releases it and calls `undo_invite` (the
`AgentInvites` port), which takes the agent back as removing it does, with no
admin: keys, repo, membership (`TeamService::take_back_team_agent`, in its
inviter's name) and seat, last. The account stays. The name is the only
required profile field: an invite without a job description and personality
seeds no identity, and the agent's first message asks what to take on.

The invite is idempotent on its `purchaseKey` (one per Invite dialog):
`team_agents` is unique on `(team_id, purchase_key)`, so a double click or a
retry after a lost answer creates nothing and answers with the first agent once
its computer is bought (a purchase still confirming counts). Before that the
first request may still take the agent back, so the repeat is a 409
(`InviteInProgress`). Only the request that created the account undoes it.

An agent's credentials never ride in the computer's enrollment, which only
names its role. Once the agent's macrod connects, the replica of
agent_harness_service holding its socket calls the internal
`POST /internal/team_agent_enrollment/{computer}/{generation}`;
`issue_enrollment` mints a fresh API key (`replace_key`, which revokes the one
it supersedes) and repo token and returns them with the computer-facing
addresses, and that replica sends them down macrod's socket
(`ToRuntimeMessage::ApplyAgent`). macrod stages them for the guest, which
installs `/var/lib/macrod/agent.env` and starts the agent.
An operator's redelivery to a running agent (`teammates_admin computers
redeliver`) calls `.../{generation}/redeliver`: `redeliver_enrollment`
(`domain/service/enrollment.rs`) is the same issue, except that the new
API key is minted beside the agent's current one (`AgentApiKeys::mint_alongside`),
which keeps working until the agent's online report presents the new key;
the report then revokes the agent's `Brain` keys minted before the one it
presented (`retire_superseded`, span field `retired_keys`). The repo token
and the browser network key are single and replaced when issued.

An agent's call voice lives in its repo as `config/voice.json`, not here. The
invite's optional `voice` seeds it (`PersonaSeed.voice`; none keeps the starter
agent's default). `GET`/`PUT /team_agents/{agent_user_id}/voice` (team admin,
flag) read and commit it through agent_git; the agent's next call uses it.
`domain::voice::Voices` serves the provider catalog and spoken samples to team
admins behind the same flag, and to an agent teammate choosing its own voice
under its creator's rollout (a team member who isn't an agent is refused);
agent_harness_service implements its `VoiceProvider` and mounts it at
`/voices`.

`PATCH /team_agents/{agent_user_id}` (team admin, flag, as the voice routes;
`domain/service/profile.rs`) changes any of `name`, `avatarUrl` (`null`
removes the picture), `jobDescription` and `voice`, at least one, each
checked as at invite (`AgentName`, the profile length, `https://`, an
Aura-2 `VoiceModel`), and answers with the agent as the list shows it.
`PATCH /team_agents/me` is the same edit by the agent itself, with its own
key (`MemberTeamRole`; `TeamAgentService::update_own`): only its own record,
404 for an account that isn't an agent of the receipt's team, gated by its
creator's rollout as its online report is. Both share one apply path after
authorization (`apply_profile_change`). One transaction updates the seat's
`persona_seed` (only the changed keys) and the account as invite wrote it:
`"User".name`/`"firstName"` and `macro_user_info.first_name` for the name,
`macro_user_info.profile_picture` for the picture, which is where every names
and pictures read finds the agent (DM title, mentions, member list). A picture
change publishes `user.picture_changed` (the `AgentPictureEvents` port,
authentication_service's `outbound/agent_picture_events.rs`), so contacts'
clients refresh it live as for a person; a name change has no event, so other
clients show it when they next read names. A generated face is drawn by
the client; the look it was drawn from (`portrait`: a colour and a
background) rides with `avatarUrl` at invite and on edit, is kept in
`persona_seed.portrait` (only the list reads it, as `TeamAgent.portrait`, so
the editor reopens on it), and is replaced whenever the picture changes: a
picture without one (an upload, or `null`) clears it, and a `portrait`
without `avatarUrl` is a 400. Then a name or job change is
committed to the agent's repo through agent_git (`agent.json`'s `name`,
`config/persona.json`'s `jobDescription`, every other key kept), which the
agent picks up as it does a voice change; a repo not created yet is skipped,
as its seed now carries the change. A failed commit is a 502 with Macro's copy
already saved, and saving again finishes it. A `voice` is kept in
`persona_seed.voice` and committed as `config/voice.json` (`set_voice`, after
the profile commit; a failure is a 502 `VoiceUnavailable`), which the
agent's next call reads from its repository's main at join; a call in
progress keeps its voice. An agent that has written its
own identity (`state/memory/identity/identity.md`) is prompted from that
instead of `persona.json`, so for it a job change lands in the file but not
in its prompt until it rewrites its identity; the rename always reaches it
through `agent.json`.

An agent's browser network is how its computer's Chromium reaches the web:
through a residential proxy leased from Macro's pool
(`domain::browser_proxies`, `agent_browser_proxies`), or directly while none
is free. `team_agents.browser_proxy_country` is the country an admin prefers
(`GET`/`PUT /team_agents/{agent_user_id}/browser_country`, team admin, flag;
the United States by default). Each proxy is one static exit IP Macro bought,
leased to one agent at a time (`lease_agent_id`, unique; removing the
teammate ends its lease by the foreign key). Its sign-in is KMS ciphertext
bound to the proxy's id (`outbound/kms_proxy_credentials.rs`).

The browser network routes (`/team_agents/me/browser_network`, `.../renew`,
`.../failed`) take only the computer's browser network key
(`x-macro-browser-network-key`, `domain/browser_network/key.rs`), never the
agent's own Macro key (403), so the agent can't read a proxy's sign-in.
The one other reader is agent_harness's CAPTCHA gateway, in its own process:
`BrowserProxyService::exit_of` gives the proxy an agent's browser runs
through now (none while it has no lease, or keeps one but fell back to
direct), read-only, so an Enterprise reCAPTCHA is solved from that same exit.
Each enrollment mints one beside the agent's key (`MACRO_BROWSER_NETWORK_KEY`
in its environment, which the guest's `macro-agent-apply` moves into the
browser network's own root-only credential; agent_harness sends it only to a
runtime whose image says it does, `browser-network-key`), Macro stores only its SHA-256
(`team_agents.browser_network_key_hash`, unique), and a new enrollment
replaces it; releasing the computer, an undone invite and removing the agent
clear it. The computer reads `GET /team_agents/me/browser_network` (`no-store`) before starting its browser: its lease (the proxy, its
generation, its country's time zone and locale, its sign-in, and Macro's
hosts to bypass), taken then if a proxy is free, or `direct`
(`noResidentialIp`). The browser always starts: whenever residential isn't
working the computer runs it directly and says why. It renews every few
minutes (`POST /me/browser_network/renew` with the proxy and generation it
holds, or neither while it has none, and `fallback`: `unreachable`,
`probeFailed` or `forwarderExited` while it runs directly for its own
reason, its lease kept): `kept` only when both match its current lease
(with `validUntil`, the provider's expiry, when it gave one),
`changed` (read the network again and restart the browser) when it leases
another proxy or the same one at another generation, `none` with no lease.
A generation (`agent_browser_proxies.generation`) is bumped by every new
lease and every import that replaces a sign-in, country or expiry, so a
rotated password reaches the browser and a stale report or check is
ignored. A lease is the agent's, not its computer's: a computer enrolled
again or moved keeps it. It ends when renewals stop (`LEASE_STALE_AFTER`,
15 min, or `PAUSED_GRACE`, 1 h, for a computer asleep or stopped; a renewal
past the grace window never keeps it: the lease ends and the agent gets in
line, even before the sweep), when the
agent moves to a free proxy in its preferred country, or when its proxy goes
bad (two failed checks in a row, or one failed check after the computer
reports it failing for its current generation while it still holds it,
`POST /me/browser_network/failed` with `probeFailed` or `forwarderExited`)
or passes its provider's expiry. A check whose tunnel fails while Macro's
gateway doesn't answer directly either is inconclusive and counts for
nothing, and bad proxies are checked like the rest: one that passes is
healthy again at a new generation. These routes answer only an agent with a
computer.

The decisions are pure, synchronous functions of what the store read, in
`domain/browser_proxies/lease.rs` (tested with plain values in its
`test.rs`): `serve_line` (who gets which free proxy), `settle` (keep, move
to the preferred country, or wait), `renewal`, `judge_check` (strikes),
`round` (lapses and stale leases), `stale_action` (the grace window),
`import_action`, `lease_age` (fresh, overdue, past the grace) and
`observation_event` (what a computer's fallback or return writes); they take the time and every fact
as arguments. Every change to leases or the line is one store operation in
one transaction under the pool's advisory lock (`POOL_LOCK`) that reads the
database's clock and the whole pool (bounded by its size), calls them and
writes what they decide: `settle` (each read and renewal: lapse expired proxies,
stamp `team_agents.browser_network_asked_at`, get in line without a lease,
serve the line, then swap to a free proxy in the preferred country, which no
waiter ahead is owed since the line was just served, and renew the lease),
`assign_waiting`, `record_check`, `lapse`, `release_stale`, and
`apply_import` (a whole list's writes, then the line, all or none). Any
change that put an agent in line serves the line before it commits, so
`none_free` is never written while a proxy is free. A lease that is simply
kept (fresh, usable, in the preferred country) is renewed without the lock,
in single-row statements, so it never holds a teammate's row and a proxy's
at once. Waiters are locked as they are served, so a country change or a
removal waits or is seen. An agent without a lease waits in line
(`team_agents.browser_proxy_waiting_since`), first come first served across
replicas, browsing directly meanwhile; a waiter whose computer hasn't asked
within `LEASE_STALE_AFTER` keeps its place but isn't served. A waiter gets a
free healthy proxy in its country, preferring its last one
(`browser_last_proxy_id`), else any; serving runs until no proxy or no asking
waiter is left. Checks are claimed (`claim_due_checks`, `FOR UPDATE SKIP
LOCKED`, `last_checked_at` set as claimed) so replicas never check one proxy
twice an interval, run eight at a time, and count only at the generation they
started. agent_harness_service runs `round` every minute: lapse, stale leases,
checks, serving the line and gauges are separate steps, and one that fails
is logged with its step (`agent browser proxy round step failed`) while the
rest run. Imports (`teammates_admin proxies import`, see
`tooling/teammates_admin/AGENTS.md`) go through agent_harness_service's
internal `POST /internal/browser-proxies/import`
(`inbound::browser_proxies_router`, with `GET .../status` and
`POST .../drain`; internal key only, counts-only answers, a refused list
named by line number), lowercase hosts, refuse a list
giving one `host:port` two sign-ins, and report `added`, `rotated`,
`revived` (a bad proxy listed again unchanged is healthy again) and
`unchanged` from what the store actually wrote.

Every change writes an `agent_browser_network_events` row stamped with the
database's clock (`leased`, `moved` with why, `released` with why, and
`direct` with `none_free` once per wait, when an agent gets in line and no
proxy serves it, or with the computer's `unreachable`, `probe_failed` or
`forwarder_exited` once per fallback (a partial unique index on `(agent_id, fallback_id)`),
and `resumed` when it is back on its lease after one; a computer's report
counts only for the lease it still holds, checked in the observation's own
transaction, so a fallback from a lease it lost writes nothing. Each `direct` is also, once committed, the log line `agent browser
runs direct` with its `reason` and the counter `agent_browser_proxy.direct`
by reason), which team admins and owners page newest first with
`GET /team_agents/{agent_user_id}/browser_network/events` (cursor
`beforeAt` + `beforeId`). Spans: `team_agents.browser_network`
(`.renew`, `.failed`, `.events`, `.exit`), `team_agents.browser_proxies.round`,
`.import`, `.drain` and `.probe`, recording proxy ids, generations and
counts, never hosts or sign-ins. The probe passes on any answer from
Macro's gateway; to an `http://` gateway (local stacks) the proxy's own
407/502/503/504 fail it (`failure` = `proxy_status`, the code in
`proxy_status`; otherwise `timeout`, `connect`, `builder` or `request`;
`verdict` is `passed`, `failed` or `inconclusive`). Gauges
`agent_browser_proxy.{usable,leased,free,bad,lapsed,waiting,waiting_asking}`
and the counter `agent_browser_proxy.rounds`; the round span records the
pool's state (`pool_state`: `healthy`, `running_low`, `exhausted`,
`line_not_served`, from `PoolState::of`) with `free` and `waiting_asking`.
An empty or exhausted pool is expected (its agents browse directly), so each
replica logs the state only when it changes: `agent browser proxy pool
exhausted` (warn: waiters whose computers are asking browse directly and
none is free), `agent browser proxy pool running low` (warn: `LOW_WATER` of
the pool leased, or none free with nobody waiting), `agent browser proxy
pool has proxies to spare` (info) and `agent browser proxy line not served`
(error: asking waiters while proxies are free, so serving the line failed;
no monitor yet). Those and `agent browser proxy marked bad` (warn) are what
`infra/stacks/monitoring/monitors/agent-browser-proxies.ts` alerts on.

`domain::people` is the People pane's read: who an agent knows and how it
feels about them, for its owner only (`ManagedBy(m)` → `m`; `Unmanaged` → the
team's owner, by `AgentTeams`; not a teammate, anyone else, a program run, a
viewer without `enable-teammate-people` or an agent outside its creator's
`enable-agent-teammates` → 404 "no such teammate"; an internal service acting
for the owner counts as a program). The records are the agent's own files,
committed and pushed with its state; the read takes them live from the
computer each time through `PeopleReader` (agent_harness_service's adapter
over the guest exec, `src/teammates/people.rs`), and Macro stores nothing from
it. Only a `Ready`/`AwaitingAgent` computer is read: `Paused` (stopped,
waking, or hibernated: the roster's `hibernated_at`) answers `asleep` and is
never woken; none, purchasing, setting up or released →
`unavailable`/`noComputer`; unhealthy or failed → `agentStopped`. Hibernation
can start after that read, so the reader asks the fleet's awake set
(`ScreenWaker::power`, over `awake_computers`) before it execs and answers
`ComputerOff` for a computer outside it, and an exec the fleet refuses as not
running (`FleetError::is_not_running`, Firecracker's `invalidState`) is
`ComputerOff` too: both `asleep`, with no error. The reader's other failures →
`outdated` (old image or runtime) or `unreachable`. `inbound::people_router` serves
`GET /teammates/{agent_user_id}/people` and `.../people/{person_key}` (a 16-hex
`PersonKey`, never an email), `no-store`, in span
`teammate.people.read_request` (telemetry id, `op`, `outcome`, counts and
`answer.bytes`; never names, notes, keys or user ids) with child
`teammate.people.owner_check`. `macro_tower_layers` keeps `{agent_user_id}`
and `{person_key}` out of the request span's `url.path`.

`domain::admission::AgentAdmission::admit(agent, team)` answers whether an
account is an agent the vault may admit, from current facts each call: its
`team_agents` row is for that team, `"User"."isAgent"` is set, it is still a
`team_user` member, a human answers for it (its `created_by`, unless that is
an agent; once the creator's account is deleted, the team's owner, read through
`agent_credentials::AgentCreators` as the teammates rollout does), and a
computer that isn't released runs it (`ComputerAgents::has_live_computer`, one read on the pool; a
purchase still confirming doesn't count). It returns the responsible human, a
typed `NotAdmitted` reason, or `Unavailable` when any dependency fails (fail
closed). `resolve(agent)` admits an account to its own team, for the vault's
`AgentDirectory`, whose adapter is document_storage_service's
`outbound/agent_directory.rs`.

An agent's status comes from its computer (`provisioning`, `paused`,
`unhealthy`, `failed`, `released`), except that an up computer is `starting`
until the agent first reports itself online and `running` after. An agent
with no computer yet is `provisioning` for `ORPHANED_INVITE_AFTER` (10
minutes) after its account was made, then `failed`: the invite that should
have bought it died. The agent reports with
its own API key: `POST /team_agents/me/online` (the starter agent calls it once
per run when its presence socket opens) stamps `team_agents.first_online_at`
once, and retires the keys the presented one superseded (see redelivery
above). Every report first tells the computer
(`ComputerService::agent_online`, idempotent), which ends its first start and
records its setup complete, so a computer that missed the first report catches
up on the next. The first
report sends the inviter the computer's `computer_setup`
ready notice (same notification id as the operator's, so an older operator's
send dedupes). `outbound/setup_notices.rs` (`IngressSetupNotices`) builds that
notification for both senders: the auth service's `AgentReadyNotices` and the
computer operator's `SetupNotices` in agent_harness_service, which sends nothing
on macrod connect for an agent's computer unless the agent already counts as
online (one invited before reports, backfilled; its workspace never reports). Not tied to the starter agent: any
agent runtime reports the same way.

`domain::oversight::AgentOversight` is what a team admin sees of an agent
beside its DM, all read only, behind the same flag, for admins and owners of
the agent's team (anyone else's agent is a 404):
`GET /team_agents/{agent_user_id}/mailbox`, `/mailbox/messages`
(`cursor`, `limit`), `/mailbox/messages/{message_id}` read the agent's own
mailbox through email_service's internal routes (the `AgentMailboxReader`
port, implemented by `outbound/email_service_mail.rs`); reading never makes
a mailbox, so `address` is `null` until the agent first uses email. One
message carries its HTML body sanitized (`htmlBody`, and `replylessHtmlBody` without the quoted thread),
rendered only through an email renderer with remote images blocked; the
agent's own routes never carry HTML. The web app's Mail pane reads the same
oversight through GraphQL (`crates/graphql_team_agent_mail`), not these
routes. `GET /team_agents/{agent_user_id}/costs?month=YYYY-MM`
(current UTC month by default) gives every UTC day's model cost in cost
cents, from ai_billing's `DailyUsageCostReader` (the `AgentModelCosts` port),
priced as billing prices usage: the days and total are everything the agent
spent (every priced `ai_usage` row; agent session usage is recorded
uncounted), and `countedCostCents` is the part counted against the AI
allowance (`count_usage = TRUE`). The computer's cost is not shown until its
awake time is metered. `GET /team_agents/me/costs` (`domain/own_costs.rs`,
`inbound/own_costs_router.rs`) is the agent's read of its own, through the
same `AgentModelCosts` port: today, the last 7 and the last 30 UTC days
(`TeamAgentSpend`, each with its counted part) and each of those 30 days,
authorized as `PATCH /team_agents/me` is (its own key, `MemberTeamRole`,
only its own record, 404 for an account that isn't an agent of the receipt's
team, its creator's rollout). Span `team_agents.own_costs`.

`mail_index` and `mail_entry` read the agent's mailbox index (email_service's
`/index` routes: received and sent mail, sends queued past a cap or failed,
with `sendState`, `sendAt` and the injection risk) instead of the provider.
DSS serves them, with `mail_message` for a message's HTML, over GraphQL
(`crates/graphql_team_agent_mail`) behind the same admin receipt.

An agent's live status line (`domain/activity.rs`) is one
`team_agent_activity` row per agent (cascading with its `team_agents` row),
written only when its line, kind or `listening_until` (the end of the
listening session the agent runs, which every viewer shows until then)
changed, each write `pg_notify`ing
`team_agent_activity_changed` with the change in JSON
(`outbound/pg_activity.rs`, which also holds the `LISTEN` side: it uses
`try_recv` and sends `ActivityEvent::Resync` after each reconnect, since
changes sent while it was down are lost).
`ActivityReports::report` (served by agent_harness_service at
`POST /brain/status`) stores the line, pushes a changed one to the viewers of
the agent's 1:1 DMs in one batch, and says who watches (an unchanged report
within 3 s reuses the last answer; the DM list is kept a minute); `ActivityFeed` gives the screen
sockets the current line and its changes. `TeamAgent.activity` is the last
line, for first paint (OpenAPI `TeamAgentActivity`); a malformed stored line
fails the read. The notification carries the report's `traceparent`; the
listener opens `team_agent_activity.relay` per change under it and hands its
own context on in `ActivityChange.traceparent`, so a screen's re-send joins
the report's trace.

The teammate sidebar's Tasks pane is kept live the same way
(`domain/tasks_changed.rs`): `TasksChangedPushes::changed` takes a
`TaskChange` (a task id, plus the assignees before and after an Assignees
change, so an agent taken off a task hears it too), asks `TaskTeammates`
which agent teammates it concerns, and pushes `team_agent_tasks_changed`
(`{team_agent_id, channel_id}`, no task content) to the viewers of each
one's 1:1 DMs through `TasksAudience`. Both audiences share
`DirectMessageViewers` (DMs and their viewers, the agent left out, eight
lookups at once). Pushes are coalesced per agent on each replica
(`PushThrottle`): one at once, then at most one more per `PUSH_INTERVAL`
(1 s), which every change inside the interval rides on. agent_harness_service
feeds it from Kafka (`src/teammate_tasks.rs`). Span
`team_agent.tasks_changed.push`: the agent's telemetry id, team id, counts
and outcome.

## Start here

- `src/domain/service.rs`: invite, list and enrollment issuance.
- `src/domain/service/removal.rs`: removing an agent and finishing a removal.
- `src/domain/service/profile.rs`: an admin's or the agent's own edit of
  name, picture, job and voice.
- `src/domain/ports.rs`: what the service needs from other crates, and
  `TeamAgentManagers`, which other services ask who manages a teammate (its
  inviter while on its team; `PgTeamAgentsRepo` answers). The harness uses it
  to admit a teammate's own connected-app routes and its owner's
  connection routes; `TeamAgentManager` says whether an account is a
  teammate and who manages it.
- `src/domain/admission.rs`: agent admission for the vault.
- `src/domain/oversight.rs` + `src/inbound/oversight_router.rs`: team
  admins' read-only mail and costs.
- `src/domain/people.rs` + `src/inbound/people_router.rs`: an owner's read
  of who their teammate knows, from its computer.
- `src/domain/own_costs.rs` + `src/inbound/own_costs_router.rs`: an
  agent's read of its own costs.
- `src/domain/browser_network.rs`: the browser network the computer runs.
- `src/domain/browser_proxies.rs`: the proxy pool, its leases and ports;
  `src/outbound/pg_browser_proxies.rs` stores it.

## Scope

- Owns: agent accounts, the `team_agents` table, enrollment issuance, the
  residential proxy pool (`agent_browser_proxies`) and its events
  (`agent_browser_network_events`).
- Not here: the computer lifecycle → `crates/hosted_runtimes`;
  membership and seats → `crates/teams`; the repo server → `crates/agent_git`;
  the agent runtime → `packages/muppet`, `packages/teammate`, and the repository template `packages/starter-agent`.

## Checks

- `cargo test -p team_agents --all-features`

## Gotchas

- `POST /team_agents` refuses an agent's program (`macro_authorization::is_program_run`, 403): creating one adds a team member, mints its key and buys a computer. A person adds one in Settings, Agents.
- The flag is a rollout gate, never authorization; team roles come from the
  receipt. Admin requests check the acting admin; enrollment checks the
  agent's creator (`agent_credentials::agent_teammates_enabled`), because
  PostHog targeting never matches an agent's own account.
- Never log or trace the agent's user id: it carries an email. Use
  `agent_credentials::telemetry_id`.
- Each enrollment rotates the agent's API key and repo token, so a lost
  earlier guest can no longer act as the agent.
- Removing an agent (and taking back a failed invite) deletes its email
  mailbox and mail through the `AgentMailboxes` port, after its keys are
  revoked: a failure is logged on `team_agents.release_mailbox` and removal
  goes on, and email_service's reconciler releases the mailbox of any agent
  no longer seated, retrying until it succeeds. A re-added agent is a new
  account with a fresh mailbox.
- Removing an agent (and taking back a failed invite) removes and revokes
  every connection its account holds through the `AgentConnections` port,
  after its computer and keys are gone and before it leaves the team. Unlike
  the mailbox this is not best effort: a failure fails the removal with the
  agent still listed, and removing it again finishes. Its owner can't see or
  revoke them once it is off the team.
- Removal releases everything but the account, each step idempotent and the
  seat last: computer, keys, connections, mailbox, repository (deleted, not
  just re-tokened), membership. The account stays deactivated so what it
  shared survives. `finish_removal` (internal `DELETE
  /internal/team_agent_removal/{team_id}/{agent_user_id}` on
  authentication_service, `InternalOnly`) runs the same steps for operators,
  with or without a seat, to finish an agent a removal left half done; it
  refuses an account that isn't an agent's, an agent seated on another
  team, and a seatless agent with no computer on that team (a mistyped team
  id). A seatless agent is named as its own remover. Enrollment skips a
  released computer, so one that redials mid-removal gets no fresh key or
  repo. `Phase::Destroying` is a released computer's terminal phase, not a
  stuck one: check `hosted_runtime_effect` for a pending Destroy instead.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Docs: `docs/design/agent-teammates.md`

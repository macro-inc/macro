# team_agents

## What it is

Agent teammates: AI members of a team, each a real Macro account with its own
Macro computer and workspace repository, behind the `enable-agent-teammates`
PostHog flag. Served at `/team_agents` in authentication_service.

## How it works

`POST /team_agents` (team admin, own credential) → flag check (fails closed) →
`validate` parses the request into a `TeamAgentInvite` (`AgentName`,
hosted_runtimes' `PurchaseKey`, profile and avatar checks), so a bad field is a
400 before anything is created →
account rows + `team_agents` row in one transaction (`"User"."isAgent"`, a
placeholder `@agents.macro.invalid` address, no sign-in) →
`TeamService::add_team_agent` (included seat, no Stripe change) → workspace
repo on agent_git (served by agent_harness_service) → `ComputerService::purchase_for_agent`, the normal
per-computer purchase with the computer linked to the agent
(`hosted_runtime.agent_user_id`); the computer is free, so nothing is
charged. The agent's email mailbox is made beside the join
and purchase (`AgentMailboxes::provision`, email_service's internal `PUT`):
a failure is logged on `team_agents.invite.mailbox`, never fails the invite,
and email_service's reconciler retries it; the team admins' mailbox read
carries where it stands (`TeamAgentMailbox.setup`) for the Mail pane. A failure before the purchase completes undoes the repo, membership
and account, newest first. The computer is handed the agent's credentials
when macrod connects, so that undo also revokes the agent's keys and
mailbox, and `issue_enrollment` issues nothing to a released computer (and
revokes the key and voids the repo token it issued as the agent was removed). If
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

An agent's call voice lives in its repo as `config/voice.json`, not here. The
invite's optional `voice` seeds it (`PersonaSeed.voice`; none keeps the starter
agent's default). `GET`/`PUT /team_agents/{agent_user_id}/voice` (team admin,
flag) read and commit it through agent_git; the agent's next call uses it.
`domain::voice::Voices` serves the provider catalog and spoken samples to team
admins behind the same flag; agent_harness_service implements its
`VoiceProvider` and mounts it at `/voices`.

`PATCH /team_agents/{agent_user_id}` (team admin, flag, as the voice routes;
`domain/service/profile.rs`) changes any of `name`, `avatarUrl` (`null`
removes the picture) and `jobDescription`, at least one, each checked as at
invite (`AgentName`, the profile length, `https://`), and answers with the
agent as the list shows it. One transaction updates the seat's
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
already saved, and saving again finishes it. An agent that has written its
own identity (`state/memory/identity/identity.md`) is prompted from that
instead of `persona.json`, so for it a job change lands in the file but not
in its prompt until it rewrites its identity; the rename always reaches it
through `agent.json`.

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
once. Every report first tells the computer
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
port, implemented next to `AgentMailboxes` in authentication_service's
`outbound/agent_mailboxes.rs`); reading never makes a mailbox, so `address`
is `null` until the agent first uses email. `GET /team_agents/{agent_user_id}/costs?month=YYYY-MM`
(current UTC month by default) gives every UTC day's model cost in cost
cents, from ai_billing's `DailyUsageCostReader` (the `AgentModelCosts` port),
priced as billing prices usage: the days and total are everything the agent
spent (every priced `ai_usage` row; agent session usage is recorded
uncounted), and `countedCostCents` is the part counted against the AI
allowance (`count_usage = TRUE`). The computer's cost is not shown until its
awake time is metered.

An agent's live status line (`domain/activity.rs`) is one
`team_agent_activity` row per agent (cascading with its `team_agents` row),
written only when its line or kind changed, each write `pg_notify`ing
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

## Start here

- `src/domain/service.rs`: invite, list and enrollment issuance.
- `src/domain/service/removal.rs`: removing an agent and finishing a removal.
- `src/domain/service/profile.rs`: an admin's edit of name, picture and job.
- `src/domain/ports.rs`: what the service needs from other crates, and
  `TeamAgentManagers`, which other services ask who manages a teammate (its
  inviter while on its team; `PgTeamAgentsRepo` answers). The harness uses it
  to admit a teammate's own connected-app routes and its owner's
  connection routes; `TeamAgentManager` says whether an account is a
  teammate and who manages it.
- `src/domain/admission.rs`: agent admission for the vault.
- `src/domain/oversight.rs` + `src/inbound/oversight_router.rs`: team
  admins' read-only mail and costs.

## Scope

- Owns: agent accounts, the `team_agents` table, enrollment issuance.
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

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
  T[authentication_service: agent removed or account deleted] -- internal key --> I[/internal/agent-mailboxes/user/agent/]
  R --> S[AgentMailboxService]
  I --> S
  S --> P[(agent_mailboxes, agent_mailbox_sends)]
  S -- one server key --> V[provider REST API]
```

| Piece | Where |
| --- | --- |
| Domain service, port, models | `crates/agent_mailbox/src/domain` |
| Provider adapter, Postgres | `crates/agent_mailbox/src/outbound` |
| Routes and wire bodies | `crates/agent_mailbox/src/inbound`, `src/wire.rs` |
| Host | `services/email_service` (`composition/agent_mailboxes.rs`) |
| Release callers | `services/authentication_service` (`outbound/agent_mailboxes.rs`): `team_agents` removal and account deletion |
| Fake provider | `crates/agent_mailbox_fake_vendor`, run by `xtask_local` on keyless stacks |

## Decisions

- **Made on first use.** The first time an agent account calls any mailbox
  route, the mailbox is created, named after the agent. Nothing provisions
  ahead of time, and only a seated agent teammate (`"User"."isAgent"` with a
  `team_agents` row) gets one (`403 not_an_agent`), so a removed agent, whose
  account stays, can't get a new one. An agent whose creator has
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
- **Sends go out at once.** An agent teammate sends and replies on its own,
  with no one's approval. The provider caps each mailbox at 10 sends an hour
  (its guardrail, set at create); Macro counts 40 a day per mailbox. A send's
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
- **Billed per call.** Each call the agent makes is billed on the teammate bill
  at the provider's per-call price, as its creator's usage kept per agent, in
  the usage ledger (`crates/usage_ledger`, `mail.*` SKUs): making the mailbox
  ($1.00, once), each send or reply ($0.01, once per idempotency key), each
  list or read ($0.005). A call whose record fails answers `Unavailable`.
  Housekeeping (the hourly cap, release, the check before a reply, screening
  arrivals) is never billed.

## Release

- Removing an agent teammate (`team_agents` delete, and taking back an invite
  whose computer failed its first start) deletes its mailbox and all its mail,
  best effort: removal finishes if email_service or the provider fails, and the
  failure is logged on the `team_agents.release_mailbox` span. A re-added
  teammate is a new account and gets a fresh mailbox.
- Deleting an account (`delete_user_data`) deletes its mailbox before the
  profile, and fails the deletion (to be retried) if that fails.
- The release deletes the provider mailbox first, then the row, so a failure
  leaves the row for a retry. It deletes the row only as it read it: a create
  that recorded its mailbox in between makes it read again and delete that
  too, and a create that finds the row gone deletes what it made.
- The release route's parameter is `user_id`, so request spans redact it.

## Configuration

| Variable | Where | Meaning |
| --- | --- | --- |
| `DEADSIMPLE_API_KEY` | Doppler `email-service` (required, `dev` and `prd`) | The provider key; startup fails without it. A key the provider refuses answers `500` and is logged. Local stacks get the fake vendor's key as a boot placeholder. |
| `OVERRIDE_DEAD_SIMPLE_API_URL` | process env | Points the adapter at the fake provider locally. |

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
- One server key can reach every agent's mailbox, so a bug in the service's
  confinement is not backstopped by the provider.

## Follow-ups

- Waking the agent on new mail (no provider webhook is consumed in v1).
- A Macro inbox view of an agent's mailbox and human access to it.
- Attaching the mailbox through IMAP/SMTP once that provider lands, and
  bring-your-own-domain hosting.
- Attachments, and native AI tools for direct-tool hosts.
- Production use needs the provider's written permission to provision mailboxes
  for customers and a Macro-owned sending domain.

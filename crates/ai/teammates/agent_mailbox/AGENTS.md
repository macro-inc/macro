# agent_mailbox

Each agent teammate's own inbox at a provider (DeadSimple, `MailProvider`
port), hosted by email_service and provisioned and released by
authentication_service. Design: [agent mailboxes](../../../../docs/design/agent-mailboxes.md). Role model for `pattern-external-provider`; keep it exemplary, change the skill when you change the shape.

## Checks

- `cargo test -p 'agent_mailbox_*' --all-features` (migrated DB).

## Gotchas

- An agent reaches only its own mailbox: routes and tools use the caller's row
  and never take a mailbox id. Team admins' read-only internal `GET`s are the
  one other way in and never create a mailbox. Check the mailbox the provider
  reports for every message: the one server key reads any mailbox.
- Mail is untrusted: read only ids from the webhook body and read the message
  back; nothing from mail enters an event or a wake text, and
  `arrivals::screen` runs before any model. It never authorizes anything.
- The agent hears of mail only from the `mail.received` teammate event
  `PgArrivalOutbox` emits before the row, in its transaction: the head row
  lock orders arrival event ids by commit. The relay only publishes Kafka.
- Automated mail wakes the agent only from a domain it expects
  (`src/domain/expectations.rs`); high-risk mail never does.
- The raw HTML body is `serde(skip)` and never reaches the agent; only the
  admins' one-message read carries it, sanitized.
- HTML-only mail (most sign-up and verification mail) has no text part: every
  provider read goes through `MailMessage::readable`, which fills a blank text
  body from the HTML (`email_utils::body_parsed`). Never read without it.
- One provider account serves every environment: mailboxes are tagged
  `macro-env:<environment>`; a webhook for a mailbox not in this database is
  answered `204` and never read.
- Creates use the row's `create_key` as the idempotency key and record the
  mailbox at once; release deletes the row only unchanged (`delete_unchanged`).
  Keep both halves. Derive provider keys with `provider_key`, never raw.
- A send past a cap queues instead of failing; check `send_by_key` before
  counting or sending, so a retry finds a send that went out. `mail.changed`
  is a fire-and-forget hint: never retry or fail a write on it.
- Provider `401`/`402`/`403` is `KeyRefused`. Only codes confirmed live go in
  `ADDRESS_TAKEN_CODES`; other conflicts retry under the same key.
- Display names become the From phrase: an allowlist checked on the NFKC form.
- Rollout is the creator's `enable-agent-teammates`; release is never gated.
- `core/src/admin.rs` runs the control plane's `mail` area at `POST
  /internal/admin/mail`: it checks each destructive command's typed `confirm`,
  refuses releasing a seated agent's mailbox, and never names the user id.
- Card snapshots (`core/src/snapshots.rs`) fill capped fields from the agent's own
  read (only `messageId`/`channelId` come in, the body cut to the excerpt); a
  reader outside the channel gets `404`.
- `tooling/scripts/register-deadsimple-webhook.sh` registers the webhook.

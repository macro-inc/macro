# agent_mailbox

Each agent teammate's own email inbox, made when the agent is created and
hosted by a provider (DeadSimple) behind the `MailProvider` port. email_service
hosts it; authentication_service provisions and releases it. Design:
[agent mailboxes](../../../../docs/design/agent-mailboxes.md). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Checks

- `cargo test -p agent_mailbox_core -p agent_mailbox_inbound -p agent_mailbox_outbound -p agent_mailbox_cli --all-features` (migrated DB).

## Gotchas

- An agent reaches only its own mailbox: routes and tools use the caller's row
  and never take a mailbox id. Team admins' read-only internal `GET`s are the
  one other way in and never create a mailbox. Check the mailbox the provider
  reports for every message: the one server key reads any mailbox.
- Mail is untrusted: read only ids from the webhook body and read the message
  back; nothing from mail enters `mail.received` or a wake text, and
  `arrivals::screen` runs before any model. Mail never authorizes anything.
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
- Provider `401`/`402`/`403` is `KeyRefused` (a deployment fault). Only codes
  confirmed live go in `ADDRESS_TAKEN_CODES`; other conflicts retry under the
  same key.
- Display names become the From phrase: an allowlist checked on the NFKC form.
- Rollout is the creator's `enable-agent-teammates`; release is never gated.
- `core/src/admin.rs` runs the control plane's `mail` area (list, release,
  delete-orphan) at `POST /internal/admin/mail` (internal key, forwarded by
  the harness): it checks each destructive command's typed `confirm` and
  refuses releasing a seated agent's mailbox. Its errors never name the
  agent's user id (an email).
- Card snapshots (`domain/snapshots.rs`) fill capped fields from the agent's own
  read (only `messageId`/`channelId` come in, the body cut to the excerpt); a
  reader outside the channel gets `404`.
- The account-wide webhook is registered by
  `tooling/scripts/register-deadsimple-webhook.sh`; email_service re-enables it
  at every startup.

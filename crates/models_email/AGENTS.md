# models_email

Wire and DB-row models for email and Gmail sync, shared across the email
services: `src/email/` splits `api`, `db` and `service`; `src/gmail/` holds
Gmail API responses. Provider calls and behavior live in `crates/email`,
`crates/gmail_client` and `services/email_service`; see
[crates/email/AGENTS.md](../email/AGENTS.md).

## Checks

- `cargo test -p models_email` (`SQLX_OFFLINE` unset).

## Gotchas

- Keep `detected_language` nullable across storage and service models; unknown
  includes older rows and ambiguous content.
- Parsed message responses carry the draft generation captured in the same SQL
  snapshot as their content.
- Preview wire names include `spam` and `trash`; folder semantics come from the
  email domain's normalized mailbox facts, not Gmail label names.
- Historical CRM messages use `PopulateCrmPolicy` (team, mailbox, work ID,
  consent incarnation, policy version). A `PopulateCrmContact` without
  `live_mail` is legacy history; new hints set it true. Keep that distinction
  through rolling upgrades: old payloads never attach a current generation.
- Scheduled-message models keep optional agent correlation; older rows decode
  without attribution.
- `SIGN_IN_SENDERS` (`src/sign_in_email.rs`) must match the senders FusionAuth
  and the auth service use; its test reads the FusionAuth stack config and the
  local kickstart, so a changed sender fails it.
- `UserProvider` includes IMAP. Use `uses_mailbox_framework` to tell durable
  organization and draft work from Gmail's queue operations; never treat a
  non-Outlook link as Gmail.
- `SendRejectionReason`, `SubmissionRefusal` and `MailboxIssue` cross deployed
  boundaries: keep their unknown fallbacks, and never put addresses or provider
  prose in a refusal.

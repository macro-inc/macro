# models_email

## What it is

Part of the Email feature: wire models for email and Gmail sync (thread and
message API types, DB row types, Gmail API response shapes), shared across the
email services.

## Start here

- `src/email/mod.rs` → `api`, `db`, `service`: the three-layer split
  (API-facing, DB row, service layer), mirroring `models_properties`.
- `src/gmail.rs` + `src/gmail/`: Gmail API response types (contacts, filters,
  history, inbox sync, labels, operations).
- `src/sign_in_email.rs`: recognizes Macro's own sign-in emails by sender.

## Scope

- Owns: email and Gmail wire and DB-row models.
- Not here: calendar sync → `crates/calendar_events`; provider calls and email
  behavior → `crates/email`, `crates/gmail_client`, `services/email_service`.

## Boundaries

- Depends on: `email_utils`, `macro_user_id`, `models_pagination`.
- Used by: `crates/email`, the email services and clients, `search_service`,
  `search_processing_service`, `calendar_service`, `teams` and `sqs_client`.

## Checks

- `cargo test -p models_email` (`SQLX_OFFLINE` unset).

## Gotchas

- Parsed message responses carry the draft generation captured in the same SQL
  snapshot as their content.
- Preview wire names include `spam` and `trash`; folder semantics belong to the
  email domain's normalized mailbox facts, not Gmail-only label names.
- Historical CRM messages use `PopulateCrmPolicy` (team, mailbox, work ID,
  consent incarnation, policy version). A `PopulateCrmContact` payload missing
  `live_mail` is legacy history; new hints set it true. Keep that distinction
  through rolling upgrades: old payloads never attach a current generation.
- Scheduled-message models keep optional agent correlation; older rows decode
  without attribution.
- `SIGN_IN_SENDERS` must match the senders FusionAuth and the auth service use;
  `src/sign_in_email/test.rs` reads the FusionAuth stack config and the local
  kickstart, so a changed sender fails it.

## Related

- [crates/email/AGENTS.md](../email/AGENTS.md) ·
  Rules: `.agents/rules/rust/architecture.md`

# email

## What it is

The core of the Email feature: Gmail and Outlook sync, thread reads, labels,
drafts, scheduled delivery, Focus, invitations and the AI email tools. Hexagonal
and feature-gated: check `Cargo.toml` `[features]` before adding a dependency.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: the domain service and the
  traits adapters implement; other crates call through the service.
- `src/domain/message_reads.rs`, `src/outbound/email_pg_repo/dynamic/`: thread
  and preview reads, including the Owned and Team page readers.
- `src/domain/mailbox.rs`, `src/outbound/mailbox_pg/`: Outlook sync, claims,
  leases and projection; `src/domain/mailbox/inbox_sync.rs` is Gmail's.
- `src/domain/scheduled_delivery.rs`: durable send admission and delivery.
- `src/inbound/axum.rs` (HTTP), `src/inbound/toolset.rs` (AI tools).

## Scope

- Not here: provider protocols → `crates/email_api_client`; HTTP and queue
  hosting → `services/email_service`; HTML parsing → `crates/email_utils`;
  statement-sized SQL → `crates/email_db_client`.

## Boundaries

- Depends on: `entity_access`, `crm`, `item_filters`, `macro_event_broker`.
- Used by: `email_service`, `graphql_email`, `ai_tools`, `calendar_service`,
  `search_processing_service`. Hosts compose adapters once and inject them;
  handlers never rebuild repositories per call.

## Recipes

- Add a route: `src/inbound/axum.rs` → `src/domain/service.rs` → adapter.
- Add a feature-gated adapter: optional dep + feature in `Cargo.toml` →
  `src/outbound/<name>.rs` → declare it in `src/outbound.rs`.

## Checks

- `cargo test -p email --all-features` (`SQLX_OFFLINE` unset; `outbound` tests
  need a local MacroDB: `just setup_macrodb`).
- Boundary-rule changes: the
  [ast-grep tests](../../docs/development/style-guide.md#email-backend-boundary-checks).

## Gotchas

- Preview queries are planner-sensitive: keep every `OFFSET 0` fence, use
  `= ANY(ARRAY(...))` not `IN (subquery)`, and keep partial-index predicates
  identical to the queries that use them. The `owned_address_read` and
  `crm_team_read` tests in `src/outbound/email_pg_repo/test/` compare optimized
  pages with the general builder; extend them for a new filter.
- Team reads restate CRM privacy in SQL (`resolve.rs`, `hidden_veto.rs` in
  `dynamic/`) after `crm_email_thread_allowed` and `entity_access`'s `crm_fut`;
  change them together (`docs/CRM_EMAIL_PRIVACY.md`).
- Made labels are visible only to their inbox's owners and managers; every new
  label read takes the reader (`label_readers` test). Outlook has no system
  labels: read inbox/junk/trash from `email_message_mailbox_facts`.
- Gmail label writes go through `stage_thread_labels`/`commit_thread_label_write`.
  Report spam and Trash are paired SPAM/TRASH + INBOX writes; never send one alone.
- A write that changes stored labels must request a search reindex, and one
  that adds labels must report `labels_gained`, or routines miss it.
- New-mail notification rules live only in `src/domain/mailbox/new_mail.rs`.
- Any new route that sends or schedules mail keeps `refuse_program_send`.
- Bump `FOCUS_RULE_VERSION` (`src/domain/focus/rule.rs`) when `decide` or
  `signals` change. `focus_thread_ids` and `focus_for_threads` restate the
  same membership tests; change both.
- Open `mailbox_pg` transactions with `PgMailboxSync::begin` and link-locking
  `email_pg_repo` writes with its `begin` (5 s `lock_timeout`). Never do work
  that grows with mailbox size inside a link-locked transaction.
- A new Outlook claim that calls Graph skips `needs_reauth` and
  `mailbox_unavailable_at` links; queued-state queries exclude abandoned rows
  (`available_at = 'infinity'`). A `sync_generation` bump rebinds unfinished
  commands as `pending`.
- `outlook.*` span fields feed `infra/stacks/monitoring` alerts.
  `email_links.fusionauth_user_id` is the credential holder, not the owner.
- Saved invitation snapshots are frozen JSONB; never re-extract them.
- Deleting mail trashes its imported documents (`document_email_release`
  trigger); moving a link inserts the new row before deleting the old one.

## Related

- Docs: `docs/architecture/email-backend.md` · `docs/runbooks/outlook-sync.md` ·
  `docs/runbooks/email-focus.md`
- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/observability.md`

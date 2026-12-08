# crm_outbound

Outbound storage, queue and client adapters. Family guide: [`crm`](../AGENTS.md).

## Map

- `call_link`: Postgres links from archived calls to CRM records.
- `companies_repo`: Postgres storage; live hint recovery and history jobs share
  eligibility reads, with write-time revalidation and distinct authority.
- `email_policy`, `phone_rollout`, `thread_exclusions`, `record_visibility`:
  Remote/default-off rollout gates (selective contribution, phones, thread exclusions, visibility).
- `lookup`, `search_repo`, `no_op_resolver`, `unfurl_resolver`: Message parent
  reader, CRM search, no-op population stub, and Unfurl metadata resolver.
- `crm_trash`, `record_merge`, `pipelines`, `email_rule_discovery`: Trash expiry,
  cross-owner merges, atomic pipelines, and bounded live rule discovery.

## Boundaries

- SQL file paths are relative to this package; preserve SQL and fixture bytes.
- `test_receipts` is test-only: binds typed internal capabilities through checked
  core factories using a fake entity-access port.
- Repository tests compile `../tests/support/company_test_fixtures.rs` under
  `cfg(test)`; `test-utils` exposes the teardown pause point to `crm_http`;
  dev-dep `crm_inbound` supplies merge AI-tool tests.

## Storage invariants

- Gate private-mail checks with the snapshot's ordered presence probe; hold
  population's privacy lock through commit and keep pure-read helpers parallel-safe.
  Scoped alias probes need runtime addresses, equal bounds, and ordering for stale plans.
- Pipeline writes map lock timeouts to typed contention; keep the 5 s wait and lifecycle lock strength.
- `crm_contact_emails.team_id` is derived from its contact on every alias
  insert/update (incl. merge reassignment). Contacts never change teams; extend
  alias maintenance before adding a contact-team writer. Readers switch to the
  scoped index only after the alias backfill deploys.
- Active legacy sync-off writes also persist domains in `crm_blocked_domains`;
  unmarked archives still disable mail until activation. Marked archive retries
  preserve their bit; explicit writers clear `archive_company_id` and restore
  removes only sourced rows. Populate archive provenance only after compatible
  services deploy; keep sync bits/union readers for contact-address vetoes.
  Mailbox cleanup retains archives whatever their sync bit; only an
  admin-authorized removal may take archived records.
- Eight `crm_email_*` tables derive `member_user_id`/`shared_macro_id` for
  `team`/`team_user`/`promoted_shared_mailboxes` FKs; keep `(team_id, user_id)` PKs and
  outbox `mailbox_link_id` trigger until writers switch.

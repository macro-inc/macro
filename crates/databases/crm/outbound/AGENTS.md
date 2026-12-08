# crm_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`crm`](../AGENTS.md).

## Map

- `call_link`: Postgres store linking archived call records to CRM records
- `companies_repo`: Postgres storage; live hint recovery and history jobs share
  eligibility reads, with write-time revalidation and distinct authority.
- `email_policy`: Remote rollout gate for selective contribution authoring.
- `lookup`: Postgres implementation of the message store's CRM parent reader
- `no_op_resolver`: Resolver stub for binaries that don't populate the CRM
- `search_repo`: Postgres implementation of the CRM search repository
- `phone_rollout`: Default-off global gate shared by manual and CSV phone writes.
- `thread_exclusions`: Remote rollout gate for owner-managed thread-exclusion writes.
- `record_visibility`: Primary-backed owner/provenance facts and private-record rollout gate.
- `unfurl_resolver`: Unfurl-backed implementation of the company metadata resolver
- `crm_trash`: The CRM Trash's expiry.
- `record_merge`: Merges across every owner of rows that name the merged records.
- `pipelines`: Atomic pipeline storage over the databases domain writer.
- `email_rule_discovery`: Bounded live rule discovery for readers and owner authoring.

## Boundaries

  same-name mirror with exhaustive conversion to the canonical domain type.
- SQL file paths are relative to this package; preserve SQL and fixture bytes.
- `test_receipts` is test-only: it binds existing typed internal capabilities
  through checked core factories using a fake entity-access port.
- The repository tests compile the shared fixtures in
  `../tests/support/company_test_fixtures.rs` under `cfg(test)`.
- `test-utils` exposes the teardown pause point to the `crm_http` suite.
- The same-family `crm_inbound` dev-dependency supplies the merge AI-tool tests.

## Storage invariants

- Pipeline writes return typed contention on lock timeout; keep their 5 s wait and lifecycle lock strength.

- `crm_contact_emails.team_id` is derived from its contact on every alias
  insert/update, including merge reassignment. Contacts do not move between
  teams; extend alias maintenance before introducing a contact-team writer.
  Readers may switch to the scoped index only after the alias backfill deploys.
- Active legacy sync-off writes also persist their domains in `crm_blocked_domains`;
  unmarked archives still disable mail until activation in a later release.
  Marked archive retries preserve their bit. Explicit writers clear
  `archive_company_id`; restore removes only sourced rows. Populate archive provenance only after compatible
  services deploy. Keep sync bits/union readers for contact-address vetoes.
  Mailbox cleanup retains archives regardless of their sync bit; only an
  admin-authorized removal may take archived records.
- Eight `crm_email_*` tables derive `member_user_id`/`shared_macro_id` for
  `team`/`team_user`/`promoted_shared_mailboxes` FKs; keep `(team_id, user_id)` PKs and
  outbox `mailbox_link_id` trigger until writers switch.

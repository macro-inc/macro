# crm_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`crm`](../AGENTS.md).

## Map

- `call_link`: Archived call-to-CRM record store
- `companies_repo`: Postgres storage; live hint recovery and history jobs share
  eligibility reads, with write-time revalidation and distinct authority.
- `email_policy`: Remote rollout gate for selective contribution authoring.
- `lookup` / `search_repo`: Message-store CRM parent reader and CRM search repo.
- `no_op_resolver` / `unfurl_resolver`: Company metadata resolvers.
- `phone_rollout` / `thread_exclusions` / `record_visibility`: Rollout gates and primary-backed visibility facts.
- `crm_trash` / `record_merge` / `pipelines` / `email_rule_discovery`: Trash expiry, cross-owner merges, atomic pipelines, and bounded live-rule discovery.

## Boundaries

- SQL file paths are relative to this package; preserve SQL and fixture bytes.
- `test_receipts` is test-only: binds internal capabilities via checked core factories.
- Repo tests compile `../tests/support/company_test_fixtures.rs` under `cfg(test)`.
- `test-utils` exposes the teardown pause point to `crm_http`; `crm_inbound` dev-dep supplies merge AI-tool tests.

## Storage invariants

- Pipeline writes return typed contention on lock timeout; keep their 5 s wait and lifecycle lock strength.
- `crm_contact_emails.team_id` is trigger-derived from its contact on every alias
  insert/update (including merge reassignment). Contacts never change teams; extend
  alias maintenance before adding a contact-team writer.
- Active legacy sync-off writes persist domains in `crm_blocked_domains`; unmarked
  archives disable mail until activation, marked retries preserve their bit, explicit
  writers clear `archive_company_id`, and restore removes only sourced rows. Populate
  archive provenance only after compatible services deploy; keep sync bits/union
  readers for contact-address vetoes. Cleanup retains archives unless admin-removed.
- Eight `crm_email_*` tables derive `member_user_id`/`shared_macro_id` FKs.
  Writers/claims key by `(team_id, link_id)` / `mailbox_link_id` with a
  single-primary `member_user_id` bridge; drop bridge when swapping PKs.

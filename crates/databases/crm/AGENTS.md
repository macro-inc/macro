# crm

CRM records and pipelines. Use the narrowest `lookup`, `search` or `email_discovery` read slice. [Core](core/AGENTS.md), [inbound](inbound/AGENTS.md), [outbound](outbound/AGENTS.md).

## Checks

- `cargo test -p 'crm_*'`; member-access changes also
  `cargo test -p 'crm_*' --all-features member_access`.
- After query changes: `just prepare_db` from `crates/databases/crm` inside Nix.

## Gotchas

- Lock order: privacy lock, then domain advisory locks, then entity rows. Never
  wait on a domain or privacy lock after locking rows, nor scan mailbox history
  under a domain lock. Population sets a 5 s `lock_timeout` and returns
  `CrmError::Contended` so its job retries.
- Find a contact by address through `crm_contact_emails` (`crm_contacts.email`
  is only the primary). Keep address and per-id reads behind `OFFSET 0`
  fences; `companies_repo/test/list_companies_for_soup_plan.rs` pins the plans.
- Guard new record tables in `mailbox_removal/qualify.sql` with `AND NOT EXISTS`
  (never `OR`) and move them in `move_owned_rows`; cleanup must preserve worked-on records.
- Merged records answer to old ids via `crm_company_aliases` and
  `crm_contact_aliases`: act on the receipt's id, not the requested one.
- `POST /crm/previews` must refuse exactly what GET record reads refuse
  (`companies_repo/test/previews.rs`); `PipelineRepo::record_names` and `record_sort_ranks` follow.
- A new address, domain or visibility writer adds the transactional hook from
  `companies_repo/email_policy/source_changes.rs`.
- Contribution and privacy controls stay available to members denied CRM
  viewing; record reads recheck `CrmTeamReceipt::check_access`.
- Import receipts never expire and are bound to the captured team
  (`ImportTeamChanged`). Import spans record only the error kind.
- Keep custom logos on `crm_companies.custom_logo_file_id`; denied viewers receive no id/URL. Bytes follow channel pictures.
- Never store an empty `crm_domain_directory` entry: resolved entries are
  permanent, and only the email pubsub workers have a real resolver.
- No `ON DELETE` actions touching the pipeline row: they wait on the write
  guard's lock and hang the request.
- Pipeline `edit` refuses `sharing` from a scoped agent session
  (`refuse_sharing`); new sharing fields join it.
- Phone rollout and rollback floor: [guide](../../../docs/agent-guide/crm.md#phone-rollout).
- Sales migrations are forward-only. `team_crm_settings.default_stages` is
  template-only. Cleanup retries the copy, then deletes complete ledger/Stage-label
  matches in 100-company pages; any unproved field retains the whole deal.
  Restore copies archived deals transactionally. Keep definitions/options,
  ledger, retirement ids and pipeline pointers while archived values need them.
- Keep duplicate SQL identical: `SoupItem::name` and pipeline record sort keys, the search
  predicate in both company list files, the company-domain contact expression.
## Related
- `docs/CRM_EMAIL_PRIVACY.md`, `SALES_BACKFILL.md`, `docs/design/crm-*.md`

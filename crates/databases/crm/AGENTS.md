# crm

## What it is

Part of CRM (Sales): a hexagonal crate for companies, contacts, and
pipelines (including the legacy-CRM → Sales migration), plus the AI
tools/HTTP/GraphQL surfaces over them.

## Start here

- `core/src/service.rs`, `core/src/pipelines.rs`: core use cases.
- `core/src/pipeline_commercial.rs`: protected Outcome and amount/currency
  identities, insert defaults and write validation, for pipelines that track a
  record; `apply_ops` runs it before stage-requirement validation. A generic
  pipeline, or one from a writer older than the migration, has no such fields.
  See the [outcome/currency design](../../../docs/design/crm-outcome-currency.md)
  for migration assumptions.
- `core/src/pipelines/requirements.rs`: stage-entry rules keyed by column and
  option IDs. `apply_ops` validates every pipeline write under the pipeline write
  guard; agent/CSV workflows use the same service. Deletions cascade rules.
- `core/src/pipeline_workflows/`: pipeline entry/field/record ops built on
  the shared `databases` engine (Sales pipelines are a `databases` consumer).
- `core/src/crm_csv.rs`, `core/src/crm_transfer.rs`: CSV import/export for
  agents and the SDK (companies, pipeline entries, pipeline exports as text or
  a saved file). Writes go through the
  pipeline workflows and `CrmService`; CSV files reach documents through the
  `CsvFiles` port, implemented in `agent_tools::crm_csv_files`.
- `core/src/record_import.rs`: `CrmRecordImports`, the companies, contacts
  and deal pipelines another CRM's import (HubSpot, Attio) writes, with the viewer's
  receipts: companies by domain (personal providers never key one), contacts
  with every free address, and company pipelines whose entries carry `Deal`,
  `Close date` and `Source link` beside the standard Stage, Outcome, Owner
  and Revenue. An existing deal entry is found from its company's entries
  (`record_entries`, indexed by record), never by scanning the pipeline.
- Import requests (`core/src/import_requests.rs`, table
  `crm_import_requests`, SQL in `outbound/src/import_requests.rs`): every
  import create names a request `{team, id}`, whose team is the one the
  import captured when its write started. In order: the caller's current
  team must be that team (else `CrmError::ImportTeamChanged`, nothing read
  or written) and have CRM access. A company, contact or pipeline write checks the
  member again inside its transaction, after its lock waits and just before
  the stamp, with a share lock on the member's `team_user` row held through
  the commit, so a removal or CRM-access change waits for the write (a
  shared member lock may follow a domain lock; never an exclusive one). A
  pipeline's create reports a refusal as `PipelineCreated::Refused`. A
  viewer in no team any more is a team change.
  Lock order and timeouts, per write:
  - Company and contact creates: an optional domain advisory lock, the team
    row `FOR KEY SHARE` (`team_exists`), the record-id advisory lock and the
    CRM writes, then the member share lock and the stamp. The five-second
    `lock_timeout` starts at the member lock.
  - Pipeline provisioning: the global team-share guard (which team deletion
    also takes, so it needs no team-row lock for that order), a team-row
    check, the storage and CRM inserts, then the member and the stamp; the
    timeout starts at the member lock.
  - Deal write (`lock_import_write`): the timeout for the whole
    transaction, the team row `FOR KEY SHARE`, the pipeline row, the
    receipt, the storage batch, then the member and the stamp.
  - Contact completion (`complete_request`): the timeout for the whole
    transaction, the team row, the receipt, then the member. Its further
    addresses are separate transactions before it.
  Team deletion locks the team row before it cascades into members,
  pipelines and receipts, so it waits for an import that holds the row,
  never a lock cycle. Every outcome of that race is typed: an import that
  loses to the deletion (its team row, reservation foreign key or receipt
  gone, or a further address's team) is `ImportTeamChanged`; one that
  commits first stands. An imported deal reports its reserved row without
  reading the pipeline back; an imported pipeline is read back, and a miss
  there is `ImportTeamChanged` once its team is gone, else `NotFound` (or
  `Unavailable` for the workflow's view, by the receipt). Contact
  completion reads its receipt, and a contact update the contact, only
  after the team row. A lock timeout or deadlock (55P03,
  40P01) on the import statements wrapped for it (the member locks, the
  company, contact and pipeline stamps, the deal's team, pipeline and
  receipt locks, completion's locks and update, and the pipeline read lock
  of an import's resume, `lock_live_for_import`) is `Contended`; other
  import statements, the deal's stamp among them, fail as storage errors.
  A made receipt is resolved as a
  replay before this call's input is validated; otherwise the request is
  reserved with a fresh UUIDv7 record id and the record's own transaction
  stamps it made, only if still unmade for that id. A company or contact
  write rereads the receipt under the record's id lock before any check it
  could refuse on, and any refused create (except a classified membership
  refusal, which stands) rereads it again: a writer whose
  record another write made meanwhile resolves the replay (never a refusal
  or another record holding the domain). A deal entry is authorized on its
  pipeline and its record before it is reserved, and again at its write; a
  contact on its explicit company. Each of those checks reads the caller's
  membership in the same statement as the grant or record (`entity_access`'s
  import checks) and classifies it first with `auth::import_access`: a team
  change or lost CRM access stands as that, even beside a direct or channel
  pipeline grant that outlived the team; an authorized caller who cannot see
  the entity gets the entity refusal (and its receipt-only replay). A contact is
  completed separately (checked: made, unfinished, its reserved id).
  Receipts never expire; they go with the team. Per kind, a replay returns:
  - company or contact (`CrmService::import_company` / `import_contact`,
    `CrmRecordImports::create_*` / `requested`): the record, or its merge
    survivor (`crm_*_aliases`), wherever it is filed now; `Unavailable` once
    deleted or no longer visible to the viewer (hidden, or under a hidden
    company). An unfinished contact is finished by its receipt's id with
    this call's further addresses, without resolving its company again.
  - pipeline (`PipelineWorkflowService::import_pipeline` /
    `imported_pipeline`): made with its stages and import fields in the one
    provisioning transaction (the blueprint's `import` mark); a replay
    returns it untouched, whatever was edited since and whatever the
    source's stages are now; `Unavailable` once trashed, deleted or not
    visible.
  - deal entry (`import_entry` / `imported_entry`): authorized on the
    pipeline and the record it tracks (a retired id resolved to its merge
    survivor) before reserving; under the pipeline guard the receipt is
    locked before the create-only defaults and stage rules, and a refusal
    before the guard rereads the receipt, so a stale writer replays; the row (with its reserved id) and the stamp
    commit in one transaction (`PipelineService::apply_import_entry`, the
    pipeline write lock's transaction through
    `DatabaseStorageTransactions::apply_storage_ops_in`, the receipt row
    locked). `Unavailable` once the row is deleted or its pipeline trashed.
  `CrmRecordImports::resolve` reads a record an import recorded without a
  request (a stopped write's marker, a teammate's link) the same way, for
  the team the import is written for (`ImportTeamChanged` otherwise): a
  company or contact by its merge survivor in that team
  (`CrmService::imported_record_now`) and the viewer's visibility of it, a
  pipeline or its entry by `PipelineWorkflowService::imported_live`.
  `CrmRecordImports::company_by_domain` and `contact_by_email` take the
  import's team too and look only in it, refusing with `ImportTeamChanged`
  once it is no longer the viewer's, so a lookup after a team move never
  matches another team's record.
  Import spans (`crm.import.*`) record `request_id` and `outcome` (or
  `error.kind`); a failure emits an error event with only its kind
  (`import_error_kind`), never the message, which can quote a record's
  name, address or stage, so these spans omit `err` (CS-22).
  The interactive `create_*_with_request_id` creates keep their own id space
  (`manual_create_id`) and are unchanged, as is `PipelineWorkflowService::create`.
- `inbound/src/axum_router.rs` (+ `axum_router/*.rs`): HTTP handlers.
- `../../graphql/graphql_crm/src/mutations.rs`: the web's GraphQL company and contact
  creates, company rename, domain edits, and merge commits use these domain
  services and return Soup effects. The SDK also uses the HTTP write routes.
- `inbound/src/pipeline_workflows.rs`: HTTP routes over the pipeline workflows
  and CSV transfers (entries by record, fields by name, options by label),
  merged into `/crm` beside `inbound/src/pipelines.rs`; the SDK's pipeline
  entry methods call them, and `GET /crm/pipelines/details` (every pipeline
  with its fields and version, as `ListPipelines` sees them) backs
  `crm.pipelines.listWithFields()`.
- `inbound/src/toolset.rs` (+ `toolset/*.rs`): AI tool definitions.
- `outbound/src/companies_repo.rs`: the Postgres adapter for companies/contacts.
- `SALES_BACKFILL.md`: how the legacy-CRM-to-Sales migration behaves.

## Scope

- Owns: CRM company/contact records, pipelines, and their HTTP/AI-tool/search
  surfaces for a team.
- Not here: the contact *graph* (who a user knows) → `crates/comms/contacts/core`;
  shared database storage/positions → `crates/databases/databases`.

## Boundaries

- Core owns authorization factories; raw capability constructors stay private.
- Inbound owns HTTP status and tool error conversion. Outbound owns SQLx and
  transactional merge effects across the participating storage adapters.
- Soup owns its three wire conversions. Integrate the paired Soup source
  before adopting the split.

- Cargo features gate what's pulled in: `lookup` and `search` are read-only,
  sqlx-only slices for other domains to depend on without pulling in
  `unfurl`/`axum`; pick the narrowest feature for a new caller.
- Depends on: `entity_access` (ports-and-adapters base), `databases` (ports),
  `filter_ast`, `item_filters`, `macro_authorization`, `properties`.
- Used by: `email`, `memory`, `agent_tools`, `soup`, `graphql_crm`,
  `search_service`, `complete_graph`; composition roots include
  `document_storage_service`, `agent_harness_service`, `mcp_service`,
  `email_service`, `agent_trigger_service`, `scheduled_action`.

## Recipes

- Add an HTTP route: `core/src/service.rs` (or a domain submodule) →
  `inbound/src/axum_router/<name>.rs` → `inbound/src/axum_router.rs` (mount it).
- Add an AI tool: `inbound/src/toolset/<name>.rs` → `inbound/src/toolset.rs`
  (register it) → its `test.rs`.
- Change pipeline behavior: `core/src/pipelines.rs` or
  `core/src/pipeline_workflows/*.rs` → `outbound/src/pipelines.rs` →
  matching test under `core/src/pipeline_workflows/*/test.rs`.

## Checks

- Core tests: `cargo test -p crm_core --all-features`.
- HTTP and extractor tests: `cargo test -p crm_inbound --no-default-features`.
- Pipeline and sales-backfill integration tests run with
  `cargo test -p backend_integration_tests --test pipelines --test pipeline_workflows --test sales_backfill`.
- Storage tests: `cargo test -p crm_outbound --no-default-features`.
  Include `merge` when checking the transactional merge adapter.
- For member-access changes, run
  `cargo test -p backend_integration_tests --test crm_http member_access`.
- Run SQLx tests with `SQLX_OFFLINE` unset against an isolated, migrated MacroDB.
  Follow the [database guide](../../../docs/development/database.md) after production query
  changes. Test-only queries compile against the database and do not belong in the SQLx cache.
- After tool input or description changes, regenerate frontend tool types using
  the [entity creation guide](../../../docs/guides/add-entity.md#13-ai-and-mcp-tools);
  CI checks the output.

## Gotchas

- Selected-email policy types live in `core/src/email_rules.rs`; their validation
  checks format/resource bounds only. Target authorization and activation are
  separate operations. Selected storage keeps legacy `enabled` false;
  recognize `enabled OR selected_enabled` for compatible grant readers without
  bypassing legacy-write guards. Keep the scalar predicate, set-based ingestion
  and inlined Team reader in parity; live contact/company selectors follow
  same-team role visibility and retain every exclusion veto. Activation is gated by default-off
  `enable-crm-selective-email-contribution`; inspection and withdrawal remain
  available independently. Keep the flag off until all PR 5 gates pass.
  Private rule controls use the membership boundary of `/crm/email-privacy`,
  including after CRM viewing denial; resolving CRM details still needs record access.

- `core/src/email_rule_discovery` owns bounded live-source discovery and work
  accounting; `outbound/src/email_rule_discovery.rs` supplies factual PostgreSQL
  reads on the caller's transaction. Reuse the same core for policy validation,
  replacement admission and Team reads. Resolve each shared source once,
  retain member visibility, and return a complete result or a named limit error.
  Keep small/folded strategies within the same ceilings; a direct-pair threshold
  switches strategy rather than rejecting an otherwise bounded policy.
  Composition roots inject this adapter through `EmailRuleDiscoveryService`;
  the lightweight `email_discovery` feature exposes it without the full CRM
  service. Admission must precede grants and preserve withdrawal after overflow.
  Batch first pages for more than eight distinct live sources; charge every
  prefetched raw row before continuing a full source. Keep the total batch within
  the remaining allowance plus one sentinel, including duplicate and foreign-team
  values.

- Private policy storage lives in `core/src/email_policy.rs` and
  `outbound/src/companies_repo/email_policy/`. Inspection must never initialize consent or move historical work. The first
  policy mutation compares the legacy observation under locks, initializes
  identity and transfers history atomically. `Existing` never creates a row.
  `email_policy_api.rs` owns opaque CAS, direct activation and trusted actor audit.
  The Settings Stop (`SetConsent { enabled: false }`) writes the same `withdrawn`
  entry when it changes the policy version, with the actor its route derives.
  Use empty struct variants for payload-free policy commands so serde rejects unknown fields.
  Fingerprint explicit authority fields, never whole mailbox/member row versions
  or sync/billing fields. A cleared same-grant reauth may preserve intent; an
  actual revocation changes version. Recheck live eligibility before granting. Worker checkpoints/completion must pass their captured
  generation, never substitute the transaction's current version. Preview starts
  compare the observed policy and slot ID; exact retries reuse the retained
  result, and replacements receive a new server-generated ID.
  Source events page raw contact/company rule references before filtering active
  revisions. Wire event insertion inside the source edit's existing transaction;
  preserve its lock order and never enqueue as a separate post-commit effect.
  Bulk teardown must keep withdrawal available: plain deletes on the no-rule
  path, then one fresh team-reference probe/coarse event; referenced deletes
  return IDs and recheck references in a new statement. Activation locks and
  revalidates live targets. Never add a team privacy lock around bulk teardown.
  `core/src/email_policy_work.rs` and its service own generation-bound history:
  raw contact pages of 100, sent-first passes, effect reauthorization and exact
  cursor completion. Source reconciliation uses stable retry receipts and system
  audit entries; matching edit hooks live in `email_policy/source_changes.rs`.
  Add the same transactional hook to any new address/domain/visibility writer.
  `email_policy_preview.rs` owns count-only work: one retained owner slot,
  stable read-only snapshot, raw pages of 100, 10,000-thread/five-minute budgets
  and conditional completion. Previewing never initializes consent. Matching
  edit hooks invalidate preview metadata; no mailbox index is added for counts.
  No worker initializes consent or activates selected contribution.

- Merges (`core/src/record_merge`, `outbound/src/record_merge.rs`,
  `companies_repo/merge.rs`, behind the `merge` feature and the default-off
  `enable-crm-merge` flag) are one use case for every record type: review
  (`POST /crm/merges/preview`, read-only, one snapshot), then commit with the
  review's revision and a request key (`POST /crm/merges`); `PreviewMerge` and
  `MergeRecords` are the tools. Admins and owners only. A flag that couldn't
  be read refuses with `merge_availability_unknown` (503: send the same
  request again), never `merge_unavailable`. The commit takes the
  privacy lock first, then the request-key check, then the CRM locks in
  writer order, recomputes the review and refuses a changed one
  (`merge_preview_stale`). Every owner moves its own rows through a function
  that runs on the merge's connection (properties, the databases ops path for
  pipeline cells, messages, favorites, notifications, saved_views, activity),
  and every changed row goes to `crm_merge_changes` with its value before.
  Notifications filed under a merged record go to the one that stays: the
  notifications inbox admits only records that exist, so left on the old id
  they would never be listed. One delivered later, or while the merge commits,
  is filed there on insert by a trigger that locks the record `FOR KEY SHARE`,
  so keep the merge's `FOR UPDATE` on its records ahead of the notifications'
  move. Rules naming
  a merged company never point at the survivor: keep turns them into its
  domains, stop removes them, each as a new revision with a `records_merged`
  entry in the owner's sharing history. Delete the merged rows last, after
  everything that would cascade from them has moved. The owners' moves are
  one step for every record type (`move_owned_rows`); each type brings its
  own records' locks, state and fold (`companies_repo/merge.rs`,
  `companies_repo/contact_merge.rs`).
- People under different companies of a company merge who share an address
  (`plan::same_address_groups`: people linked by shared addresses) are merged
  in the same commit when it names one people merge per group (`people`;
  `keepPeople` on the preview chooses whom each keeps). The preview keeps
  `blocked: same_address_people` beside `people_merges` for older clients, and
  a commit naming no people is refused as before. `lock_company_merge` locks
  the domains of every grouped person's addresses with the companies' before
  any row. Each group is its own people merge (`fold_people`) with its own
  `crm_merges` row, keyed by a v5 of the commit's request key. Its contacts
  stay locked from the review; its owned rows and the sharing rules are read
  again before its fold (and the company's before the company fold), since
  an earlier group's merge can rewrite a cell naming people of both or a
  teammate's rules. The teammate gets one notice per commit, about companies
  when a company rule of theirs changed. At most `MAX_PEOPLE_MERGES` groups;
  an archived person or more than 11 people blocks a group.
- A contact merge locks every address's domain, keeps the survivor's name,
  company and primary address (one without a primary takes its oldest after
  the merged contacts are deleted), adds the others' addresses after its own
  and each mailbox source once, and spans their interaction dates. Someone
  under another company with a work address (or no address) blocks it
  (`different_companies`), as a contact edit couldn't move them. Sharing
  rules naming a merged contact become rules for its addresses with keep,
  and lose that contact with stop; their other selectors stay. CRM lists
  hold companies only, so contact merges leave them alone.
- A company merged away keeps answering to its old id through
  `crm_company_aliases`: the `/crm/companies/{company_id}` routes, the company and
  pipeline tools, a contact's company, record associations and `/crm/previews`.
  The company extractor and GraphQL contact create share
  `CrmCompanyReceipt::for_user`. It mints the receipt for the company the id
  names now, so act on the receipt's id. The tools use `company_receipt`.
  A contact merged away does the same through `crm_contact_aliases`: the
  `/crm/contacts/{contact_id}` routes (the contact extractor), pipeline entries,
  record associations, `/crm/previews`, and a contact's discussion and
  properties. Previews stay keyed by the requested id and name the other in
  `mergedInto`. Soup and search filters match company and contact ids as given.

- Company lists with at most 500 explicit IDs and policy target reads probe the
  primary key behind `OFFSET 0` before applying team/visibility filters. Keeping a team
  predicate inside the probe lets stale plans scan the team per ID. For target
  locks, resolve authorized IDs first, then lock that set in ID order; a locking
  lateral can lock foreign rows before its outer filter and sort. Larger company
  ID sets keep their set-based join; the output page limit does not cap input IDs.
  Such a list reads the viewer's views of its IDs once, in one `MATERIALIZED`
  read that returns uuids (`listed_views`): under 30 ms for 500 IDs on Postgres
  14 whatever the viewer's history. A view-time seek per company was planned as
  a sort of the viewer's whole history for every company (about 2 s for 2,000
  company views), and a text join cast each company's id once per view.
  `test/list_companies_for_soup_plan.rs` holds both plan modes, on fresh and
  stale statistics, to that one read.

- A generic pipeline has `record_type: None` and an unprotected primary column,
  which can change type or be deleted, leaving `primary_column_id` naming no
  column; `referencing_rows` reads tracked pipelines only. Don't add `ON DELETE`
  actions touching the pipeline row: they wait on the row lock the write guard
  holds, and the request hangs.
- The Pipelines card (`entries`) starts from the records: `referencing_rows`
  reaches primary cells through `idx_ep_database_row_references_gin` (keep its
  literal `entity_type`/`type` predicates, the guarded uuid cast, and the
  materialized CTE that keeps a generic plan from probing once per pipeline),
  grants are read for the holding pipelines only (`get_pipelines_access`, fenced
  per pipeline), and one `lock_live_many` guard
  covers every pipeline while `storage_tables_rows` reads their columns and
  cells. Never start it from the viewer's pipelines or lock them one at a time:
  that cost grew with every pipeline the viewer can see.
- A project's Referenced by (`PipelineService::rows_referencing`) reads the
  rows of live pipelines, tracked or generic, whose cell in any column names
  the project, through the same partial GIN index and guarded uuid cast as
  `referencing_rows`, then keeps the pipelines the viewer has grants on
  (`pipelines_access`, which follows CRM access). A tracked row carries its
  primary record, a generic one its primary text.
- Pipeline board-position reads require a pipeline View receipt, hold its live
  lifecycle guard, and scope the view to its backing table/database through
  `DatabaseStorage::storage_view_positions`.
- `core/src/generic_email_domains.rs` filters both manual company creation
  and email-driven contact population. Cover legitimate company-domain
  exceptions with regression tests when correcting the blocklist.
- `resolve_association` also accepts `CrmAssociation::Activity`: all records in
  teams within the viewer/verified-bot scope, excluding hidden rows
  even for admins. Preserve distinct contact IDs that share an email; returned
  domains and addresses constrain the viewer's mailbox, not team email access.
  `activity_property_edges` returns the items whose Companies or Contacts
  property names a record of the same scope: it reads only the scope's visible
  company and contact ids and probes each property's partial GIN index once
  per id, so its cost follows the scope's records (about 2.6 us and 2.4
  buffers each warm: 38 ms for 4k companies and 10k contacts), never other
  teams' property rows. Keep each probe a fenced lateral: as a plain join, a
  selective kind filter flipped the plan into testing every record against
  every property row (1.8 s). Revisit if a team's records near 40k (100 ms).
  Keep its visibility rules identical to the Activity arm's. It reads the
  pool `with_activity_edges_replica` names, the replica for DSS's list Soup,
  after checking the viewer's current permitted teams on the primary. Record
  data lags like the rest of a list: a record hidden moments ago can still
  match, and a record just added may not yet. Membership removal and CRM access
  revocation take effect on the next request. Each item still passes its own
  source's access check. Every other CRM read and write stays on the primary.
- An archived call links to the companies whose domain a participant's address
  is at, and separately to every visible contact of the team holding the
  address as any of its addresses, with or without a company, together with
  that contact's company (`outbound/src/call_link.rs`). A contact under a
  hidden company links neither, and a team's own members never match its CRM. Calendar events and
  bookings have no link by attendee address: they reach a record only through
  a Companies or Contacts property someone set, a reference, or the call held
  for them.

- Manual companies require a name and accept an optional domain; explicit
  contact creation accepts any valid email, including personal providers.
  A contact created without naming a company (`create_team_contact`: New
  contact, `POST /crm/contacts`, the SDK, the CreateContact tool) is filed by
  its email domain as population files one: under the team's company for the
  domain, created when missing (no name of its own, not `manually_created`,
  directory entry ensured first). It stays without a company for a personal
  or generic provider, a blocked domain or a hidden company, and records no
  mailbox source. Do not apply manual
  creation rules to capture/consent; see `docs/design/crm-contact-creation.md`.
- Contacts created before that rule are filed only by an operator:
  `POST /internal/crm/teams/{team_id}/file-unfiled-contacts`
  (`core/src/contact_filing.rs`, internal credentials, mounted by storage) files
  one batch of a team's `manually_created` contacts without a company (a
  contact sync left without one, or an archived one, is counted and skipped;
  sync never creates a company for an archived contact) by the
  same rule, under a contact edit's locks, paging by address along
  `crm_contacts_unfiled_email_idx`, and returns counts per outcome.
  It defaults to a dry run and is safe to repeat. Never call it from a worker
  or a migration: one import can hold thousands of domains.
- `GET /crm/companies/by-domain` (SDK `crm.companyByDomain`) resolves the
  team's company for one domain through `crm_domains_team_id_lower_domain_unique`
  and reads it as `GET /crm/companies/{id}` does, without contacts; a member
  gets nothing for a hidden company. It is exact and current, unlike the
  indexed company search, so agents use it after a duplicate-domain 409.
- Contact setters add or remove an address, choose the primary, link a first
  company for any contact without one, switch company for a personal-provider
  primary, or unlink a company; the rules live
  in `core/src/contact_update.rs`. Validate under the contact lock and reject
  same-team duplicates without disclosing restricted matches. A new address
  must be free across the team; a link, switch or unlink re-checks every
  address the contact holds. Preserve ID, archive and sources.
- A person's LinkedIn profile is `crm_contacts.linkedin_url`, set and cleared
  by `PUT`/`DELETE /crm/contacts/{id}/linkedin` (`CrmService::set_contact_linkedin`,
  the receipt and visibility rules of a rename). `core/src/contact_linkedin.rs`
  stores only `https://www.linkedin.com/in/<slug>` and refuses anything else
  (`CrmError::InvalidRequest`, 400) before any write. A people merge folds it with
  `plan::plan_linkedin`: the survivor's, else the first source's by id; the
  review shows the others as `linkedinConflict` and binds them in its revision.
- Company domain setters (`core/src/company_domains.rs`, `PUT`/`DELETE
  /crm/companies/{id}/domains`, the `AddCompanyDomain` and
  `RemoveCompanyDomain` tools) add or remove one of a company's
  `crm_domains`, validated under the exclusive team privacy lock, the
  domain's lock and the company row. Any member who can see the company may
  edit; a domain another company of the team tracks is refused
  (`CompanyDomainTaken`, naming it only to a caller who can see it). An
  added domain is dated after every domain the company holds, so the
  primary domain and the name never change; the primary that names a
  company without a team name can't be removed. A company whose sync is off
  keeps its domains out of sync, so adding one passes the mailbox-domain
  guard and removing one is admin-only and schedules history. Edits mark
  the company `manually_created`, record a company matching change, never
  attach existing contacts, never delete contacts or mail, and write the
  directory only through `ensure_domain_directory_entry`, as creation does.
- A company-domain contact has a company and an address on one of that
  company's `crm_domains` (`CrmContact::company_domain_emails`; there is no
  stored marker). It cannot be unlinked or moved, and its last such address
  cannot be removed. Read queries and the edit path compute it with the same
  SQL expression; keep them identical.
- Removing an address deletes only its `crm_contact_emails` row. Mailbox sources
  stay, removed addresses are not remembered, and later mail from one may file a
  fresh contact. Removing the primary promotes the oldest address left.
- Personal sync and cleanup resolve one same-team/email contact across all companies,
  including hidden rows; skip ambiguous identities and preserve manual company choices.
- Serialize single and bulk source teardown company-before-source/contact, and
  re-read the target after waiting; orphan deletion must not cascade a new manual link.
- CRM availability requires current membership and effective `team_user.crm_access`;
  admins/owners always qualify. Recheck `CrmTeamReceipt::check_access` on CRM
  record and shared-setting operations; aggregate Soup/search paths return no
  denied records. Entity receipts and requester-side email grants use the same
  primary-backed predicate.
  Contribution consent is independent and remains manageable after CRM denial.
  Team preference writes remain disabled by the rollout gate until old removal
  writers have drained; that gate never weakens these read checks.
  `/crm/member-access` reads authority even for a denied viewer; storage's response
  opt-in response hint lets an open client retire stale snapshots. Only that
  hint has a three-second per-instance cache; receipts and the authority endpoint
  stay fresh. See `docs/CRM_EMAIL_PRIVACY.md` for the request header and latency.
  Client retirement is shared by the browser/native cache owners in
  `soup_filter_cache_adapter::permissions`; preserve authored queue state while
  removing copied response content, including derived mail and property records.
- Population is independent of the contributor's CRM viewing permission.
  Population takes the shared `crm-email:{team}` advisory lock, then the
  `crm-contact:{team}:{link}:{email}` lock (which `depopulate_contact` also
  takes before its domain lock), parent team `KEY SHARE`, an unlocked admission
  probe and mailbox scan, then fresh mailbox/member/consent guards before the
  domain advisory lock and entity rows. Never hold the mailbox row lock through
  the history scan: overlapping populations can starve an exclusive sync writer.
  Recheck live mailbox, membership and captured consent generation after the scan
  in `READ COMMITTED`; keep the privacy/contact guards across both phases so
  exclusions and teardown cannot invalidate its results. Check the two message
  witnesses and matched contacts by primary key after authority: changed evidence
  returns `Contended` for an unlocked retry, never a history scan under the row
  guard. This neither re-evaluates a witness thread's privacy rules nor freezes
  other mailbox history. Never run the mailbox
  scan under a domain lock: a team backfill queues every population of the domain
  behind it. Population transactions set a five-second `lock_timeout` and
  return `CrmError::Contended` so their job is deferred, not held. Privacy changes
  take the exclusive privacy lock before domain/entity locks. Keep locks through
  commit; never wait on a domain or privacy lock after acquiring CRM entity
  rows. Only shared team, mailbox and member row locks may precede a domain lock,
  and no domain-lock holder may lock those rows exclusively. The one shared
  member lock taken after a domain lock is an import create's `team_user`
  `FOR SHARE` (with a five-second `lock_timeout`, returning `Contended`): it
  is the last lock of the transaction, followed only by the receipt stamp,
  so nothing may be acquired after it.
  A population scans the address history once, inside that transaction:
  `may_contribute_contact` is admission only, `populate_changes_nothing`
  skips a company-domain job before any scan, and a personal-provider address
  the team keeps out is refused before it. Email sync queues a job per message and
  address, so a busy contact's jobs are mostly duplicates; a scan ahead of the
  no-op check ran for each of them and hit the 15-second cap on large mailboxes.
  Manual creation retains domain/parent/entity ordering without email consent.
  Contact field edits take exclusive privacy coordination before discovery/domain
  locks because reassignment changes contribution eligibility; they never require
  consent or enable sync. Assigned personal contacts under disabled parent sync
  retain their identity/company but receive no email-derived source/history writes.
  Legacy enable is a compatibility no-op; disable/purge is retired.
- Bound pipeline read- and write-guard waits, and contact population lock waits,
  with a transaction-local five-second timeout so waiters release pool
  connections needed by the holder's work.
- When depopulating an email, prefer its domain-linked contact over a manual
  unfiled record so mailbox-source teardown reaches the synced contact.
- Thread exceptions live in `crm_email_thread_exclusions`, scoped to one
  team/member/mailbox/thread; mutations, paginated listing and the optional
  `thread_id` lookup on that list are owner-only. The optional `consent_only=true`
  projection on `GET /crm/email-privacy` reads only the current mailbox and
  effective consent, with the same authorization and 15-second read timeout;
  leave domain-list queries on the full settings path. Exact lookup returns zero or
  one row without a cursor through an indexed owner lookup; reject it with
  `after`.
  Keep these contribution controls available to members denied CRM viewing,
  like mailbox consent; use membership authority without `check_access`.
  Require `enable-crm-thread-exclusions` in the domain before set/clear, failing
  closed when unavailable. Keep `crm_email_thread_excluded`, the Team reader's
  `ALLOWED` rule and the set-based interaction scan in parity.
  Another contributor's copy remains eligible. Restore queues backfill; exclusion
  preserves records and prior interaction dates, like personal blocked domains.
- Domain exclusions affect contribution and CRM email reads, never record
  visibility. Preserve archive state on block/unblock and consent withdrawal.
  Apply `core/src/email_privacy/mailbox_domains` before every new exclusion:
  team blocks (including company sync-off/archive) protect all members' connected
  primary mailboxes; personal blocks protect the caller's. The adapter gathers
  and locks mailbox facts before domain/entity locks and invokes domain policy
  within the write transaction. Full settings report existing matches without
  removing them; consent-only and the three eligibility readers stay independent.
- Keep ambiguous CSV contact lookups unresolved without creating records for
  them; continue valid rows, but propagate lookup storage and authorization failures.

- `POST /crm/previews` titles up to 100 companies and 100 contacts in one
  read for web chips (`outbound/src/companies_repo/previews.rs`). It must
  answer each record as `GET /crm/companies/{id}` and `GET /crm/contacts/{id}`
  do (current membership and effective CRM access; members see no hidden company, hidden contact, or
  contact under a hidden company; the name and first domain the read returns,
  domains ordered by `created_at`, then id), and leave out any record the
  reads refuse (401, for a missing record too). Change both together;
  The `crm_http` integration suite compares them for every role and caller,
  including revocation and regrant on the same session and contact-page route.

- `POST /crm/pipelines/{id}/previews` (`PipelineService::record_previews`)
  and the workflows' `row_records` name the records a pipeline's rows
  reference for anyone with View on it, a member denied CRM access included:
  `PipelineRepo::record_names` applies the `/crm/previews` visibility without
  the CRM access flag (current membership of the record's team, no hidden
  record for a member), so change it with `companies_repo/previews.rs`. The
  route checks each id against the pipeline's primary cells
  (`referencing_rows`, at most 100 ids); `row_records` takes rows already read
  through the receipt and skips that probe, which reads about 60 buffers per
  id. The grant never opens a record.

- Keep team/visibility filters outside the per-history-ID `LIMIT` in
  `list_companies_for_soup.sql`, so stale team estimates cannot replace the
  `crm_companies_id_text_idx` lookup with a team scan for every viewed record.
- `CrmCompanyListSort::Name` orders by the name a list shows, lower-cased in
  ICU's root collation, unnamed last both ways, ties newest interaction then
  id: a company's custom or directory name, else its primary domain
  (`list_companies_by_name.sql`); a contact's name, else its primary address
  (`contact_listing.rs`). Keep both keys identical to `SoupItem::name`, which
  the next page's cursor carries. Most company names come from the primary
  domain's directory entry, which no index orders, so a name page reads every
  candidate's key under a 15-second timeout: about 25 ms for 4k companies and
  110 ms for 20k on Postgres 14. Keep the directory probe a `LATERAL ... LIMIT
  1` (joined plainly, a later page hash-joined a scan of the whole directory)
  and the page's view times one `MATERIALIZED` read (a per-company seek sorted
  the viewer's whole history for every company under a custom plan).
- A company search (`CrmCompanyLiteral::Search`, the listings' `search`
  parameter) keeps the companies whose name (their own, else a domain's
  directory name) or any domain contains the text, case-insensitively, in every
  branch of `list_companies_for_soup.sql` and `list_companies_by_name.sql`, so
  it pages in the list's sort like People's `crmContactSearch`. A rare match
  reads the team in index order with a domain probe per company, under the same
  15-second timeout as the name page: on Postgres 14, 108-180 ms for no match on
  a 20k-company team, 15-22 ms for a common term, 5-23 ms on a 1k team, and the
  unsearched list unchanged. Keep the predicate text identical in both files.
  Before the repository, the service narrows a website address to its host
  (`core/src/company_search.rs`): it drops a scheme and a leading `www.`, and a
  path or query from text that reads as an address, so web, SDK and agent
  searches all match a pasted URL. The `ListCompanies` tool filters its own
  fetched page with the same function (`retain_search`).

- Company names/logos live in the global `crm_domain_directory`. Only the
  email pubsub workers carry a real `CompanyMetadataResolver`, using public
  homepage metadata through `unfurl`; every other
  binary uses `NoOpCompanyMetadataResolver`, which leaves a pending entry
  (NULL `enriched_at`) that `CrmServiceImpl::enrich_pending_domains` resolves
  later with bounded retries. Never store an empty entry for a domain no
  resolver answered for: resolved entries are permanent.
- Apollo enrichment has been removed. Historical provider fields in the
  directory remain readable; do not clear existing metadata or drop columns
  as part of provider removal.
- Contacts carry their own `team_id`; `company_id` and `email` are optional.
  Scope contact reads by `ct.team_id` and LEFT JOIN the company for its
  `hidden` flag and name. Email sync files personal-provider addresses
  (`is_personal_email_domain`) as company-less contacts when no identity exists and the team
  turns `exclude_personal_emails` off; `crm_blocked_domains` stops sync per
  domain. CRM-scoped previews accept eligible company-less contacts using
  their team and email address. Company-less contacts add no independent
  thread-access grant, but hidden ones suppress their team's
  CRM-derived grant for members; independent access grants still apply.
  For a work address whose sole holder is a manual unfiled contact with that
  primary address, sync refreshes the existing contact and preserves its company
  choice. Domain company population still runs on its own.
- Every address a contact is known by is a row in `crm_contact_emails`, stored
  trimmed and lowercased. `crm_contacts.email` is the primary address, and a
  trigger records it in that table. Find a contact by address through
  `crm_contact_emails` (sync, teardown, email scope, thread access, call
  linking, the activity scope); read `crm_contacts.email` only to display the
  primary. Contact search and listing still match the primary only.
  The table has no team column, so a read by address starts from the address
  index and a read by team probes it once per contact: keep both behind their
  `OFFSET 0` fences, or the planner joins against every team's addresses.
  Company-domain population still
  upserts on company and primary, but first looks for a contact that holds the
  address as a further one and refreshes it instead: under the domain's
  company, or anywhere in the team when nobody is filed under the domain with
  it. A mailbox source is recorded per contact and mailbox, not per address:
  `depopulate_contact` keeps it while that mailbox still has mail with another
  of the contact's addresses (`other_address_mail.sql`), checked before the
  domain lock like population's mailbox scan. Mail the provider no longer has
  (`provider_missing`, an Outlook deletion) counts nowhere: not there, not in
  the email service's cleanup gate, not in `interactions.sql`; keep the three
  in step, as a Gmail deletion removes the row.
- The stages new pipelines start with are the team's
  `team_crm_settings.default_stages` (`core/src/stages.rs`, `GET`/`PUT`/`DELETE
  /crm/stages`; NULL is Macro's seven). They are only a template: editing or
  resetting them changes no pipeline and no company. Customized teams'
  companies still hold their own Stage on the team "Deal Stage" definition,
  which nothing writes any more (the properties service refuses value writes
  of it and of Stage, Owner and Revenue), and `legacy_stage_ids` still maps
  those values for display until they are removed. `crm_company_deal_copies`
  records their copy into Company deals pipelines (`SALES_BACKFILL.md`): the
  cleanup deletes a value only while it equals the ledger's `source_values`,
  and a Stage only while its option's label is still the ledger's `stage_label`.
- The Sales migration (`SALES_BACKFILL.md`) is forward-only and additive —
  its down migration refuses to erase completion or user edits; never revert
  it to undo a bad migration, only the application code that reads it.
- The pipeline `edit` route refuses `sharing` from a scoped agent session
  (`agent_correlation::context::refuse_sharing`, 403); a new sharing field
  joins that check.
- Mailbox removal (`core/src/mailbox_removal`, `inbound/src/mailbox_removal.rs`,
  `companies_repo/mailbox_removal.rs`) removes what one mailbox alone added:
  preview (`POST /crm/mailbox-removals/preview`, read-only) and remove with
  its revision and a request key (`POST /crm/mailbox-removals`), the Trash
  under `/crm/trash`. `mailbox_removal/qualify.sql` is the one rule both use:
  a person whose only source is the mailbox and whom nobody worked on, a
  company whose people all qualify and nobody worked on (a visible company
  with `email_sync` off is the team's opt-out and stays, as teardown keeps
  it; an archived one is the same opt-out, which only an admin or owner can
  lift, so it qualifies only when `remove` reads an admin under its lock and
  the preview's caller is one). A new way to work on
  a record (a new owner of rows that name it) adds a probe there, or a
  removal deletes work: an `AND NOT EXISTS` on an index, never an `OR`, which
  turned a 20,000-person mailbox's qualification from under a second into
  53 s. Mailbox teardown (`depopulate_link_in_team`, on mailbox deletion and
  when a member leaves the team) deletes the same set, archived companies kept,
  then drops the link's remaining sources, so worked-on records stay without
  them; never give teardown an orphan rule of its own. Like a removal, it
  locks the set's people after the companies and qualifies again before
  deleting: a rename locks only the person, and a deleted company takes its
  people with it. One correspondent's teardown (`depopulate_contact`, from the
  nightly cleanup and the `DepopulateCrmContact` job) passes the person as
  `$4` and deletes what that returns, after locking their company and then
  them. A member removes for
  their own mailbox, an admin for any;
  an admin's removal stops a still-sharing mailbox first (`stopped_by_admin`
  in its sharing history, and a notice to its owner sent after the removal,
  with only the counts it moved to the Trash, or none if it failed). The
  stop, removal and notice run in a task the request awaits, so a dropped
  request still finishes them. A counted notice's id comes from the stop's
  history entry: an admin's later removal of a mailbox whose consent version
  still stands at that stop, give or take the merges recorded since (the
  retry after the counts changed), sends the stop's counts, once while the
  notification is kept (30 days). A removal that took
  every person a mailbox found leaves it out of `shared_mailbox`, so `remove`
  answers a retry for an unlisted mailbox from its request key
  (`replayed_removal`, for the owner or an admin). Removed rows are deleted
  with a JSON copy in `crm_removed_records`; a restore re-inserts them under
  their own ids and skips any whose domain or address CRM has again; skipped
  ones leave the Trash with the rest. A removal's detail lists archived
  records only to admins, as other CRM reads do. A restore matches rows against arrays
  as large as the removal, so its transaction forces custom plans (a generic
  plan searched each array once per row: minutes for 100,000 people). Nothing
  touches `crm_blocked_domains`. `crm_trash::purge_expired_removals` (the
  `trash_purge` feature, sqlx only) is what `deleted_item_poller` runs after
  30 days.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skill: `database-core`

# crm_core

The domain: models, ports and services. No I/O. Family guide: [`crm`](../AGENTS.md).

## Map

- `model`: Domain models for CRM records
- `record_visibility`: Owner-only record policy and eligibility; authoring stays
  unavailable until all readers, mail rules and lifecycle writers are deployed.
- `email_privacy`: Individual mailbox consent and domain exclusions for CRM contributions.
- `email_rules`: Bounded rule definitions and audit vocabulary for selected contribution.
- `email_rule_discovery`: Bounded live-rule discovery shared by authoring and email reads.
- `email_policy`: Consent-generation storage for policy APIs and background work.
- `email_policy_api`: Own-member rule authoring, consent CAS and verified provenance.
- `email_policy_preview`: Bounded asynchronous own-mailbox count previews.
- `email_policy_work`: Generation-bound history and live-source reconciliation contracts.
- `generic_email_domains`: Static list of generic/personal email-provider domains to exclude from CRM populate
- `companies_repo`: Persistence port for CRM companies
- `company_metadata_resolver`: Outbound port for resolving company metadata from a domain
- `service`: CRM use cases; lost live population hints use eligible stored mail,
  while personal contacts retain their exclusion-first admission.
- `stages`: The team's default stages for new pipelines, behind `edit_stages_role` for writes.
- `contact_filing`: Operator-run filing of manual contacts under their email domain's company
- also: `auth`, `call_links`, `search_repo`, `search_service`, `association`, `contact_listing`, `crm_csv`, `crm_transfer`, `import_requests`, `mailbox_removal`, `pipeline_workflows`, `pipelines`, `previews`, `record_import`, `record_merge`, `pipeline_commercial`, `contact_update`, `company_domains`, `company_search`, `contact_linkedin`

## Boundaries

- Owns models, ports, authorization factories and pure policy.
- Authenticated receipt factories preserve lookup, permission validation and
  mint order. Internal factories retain the supplied typed capability and
  derive team facts from the checked port.
- Storage repeats pure email-rule reference validation under its locks.
- Domain service tests use a local no-op metadata fake.

- Company pipeline Last Interaction is a viewer-authorized projection before storage
  filtering and paging; never persist its values in shared row cells. Its stable
  metadata identity survives deletion, and legacy upgrades hold the pipeline write
  guard through schema creation and marker commit. Failed upgrades leave reads usable.
  Deduplicate projected records per request and share its 15-second deadline across
  all batches; emit aggregate counts and budget exhaustion without partial results.

- Keep import replay checks and post-save field comparisons on `read_stored_rows`;
  activity projection belongs only on reads that expose computed values. Imported
  field names take precedence over the computed field, which gets an unused suffix.

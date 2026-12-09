# crm_core

Models, ports and services; no I/O. Family guide: [`crm`](../AGENTS.md).

## Map

- `model`, `companies_repo`, `company_metadata_resolver`, `generic_email_domains`: Domain models, ports and generic/personal domain exclusions.
- `record_visibility`: Owner-only policy/eligibility; authoring stays closed until
  all readers, mail rules and lifecycle writers are deployed.
- `email_privacy`, `email_policy`, `email_policy_api`: Per-mailbox & shared-inbox
  consent, exclusions, generation storage, rule authoring, CAS and provenance.
- `email_rules`, `email_rule_discovery`, `email_policy_preview`, `email_policy_work`:
  Bounded rules/audit, live-rule discovery, async count previews and history work.
- `service`: CRM use cases; lost live hints use eligible stored mail, while
  personal contacts keep exclusion-first admission.
- `stages`: Team default stages for new pipelines (`edit_stages_role` for writes).
- `contact_filing`: Operator-run filing of manual contacts by email domain.
- also: `auth`, `call_links`, `company_logo`, `search_repo`, `search_service`, `association`, `contact_listing`, `crm_csv`, `crm_transfer`, `import_requests`, `mailbox_removal`, `pipeline_workflows`, `pipelines`, `previews`, `record_import`, `record_merge`, `pipeline_commercial`, `contact_update`, `company_domains`, `company_search`, `contact_linkedin`, `contact_phones`

## Boundaries

- Owns models, ports, authorization factories and pure policy.
- Authenticated receipt factories preserve lookup, permission validation and
  mint order. Internal factories retain the supplied typed capability and
  derive team facts from the checked port.
- Storage repeats pure email-rule reference validation under its locks.
- Service tests use a no-op metadata fake.

- Company pipeline Last Interaction is viewer-authorized, never stored in shared
  cells: project before filtering/paging only when a query uses activity (filter,
  sort, or dependent formula); project returned rows otherwise. Its metadata id
  survives deletion; legacy upgrades hold the write guard through column and
  marker commit, leaving reads usable on failure. Deduplicate records per request
  with one 15-second deadline, reporting counts and budget exhaustion without partials.

- Keep import replay checks and update field comparisons on `read_stored_rows`;
  activity projection belongs only on reads that expose computed values. Imported
  field names take precedence over the computed field, which gets an unused suffix.

- Pipeline workflow sort edits target saved views with the read table version
  (All records is browser-local); apply sort before schema cleanup and refuse
  sorting by a field deleted in the same edit.

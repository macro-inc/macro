---
pr: 8449
title: "fix(crm): keep unresolved company domains pending and enrich them later"
date: 2026-10-21
area: "crm"
crates:
  - "crm"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-334c6ec59d818a2c7251d13e1b5b04a943f677e749735806a7e137743c5afc7c.json"
  - ".sqlx/query-81e64debfcca3111e88cbdce997a9eb11fb0d1c66828a4361f7de63f9dffa91b.json"
  - ".sqlx/query-c4998096a67401510c7d65a72a503c6df9b9c79085da41b4569854f81f6444dc.json"
  - ".sqlx/query-fa0410f4a8b799f01b4a582582d0baafac16a1058e7017d63813abf87b340e4a.json"
  - "Cargo.lock"
  - "crates/crm/AGENTS.md"
  - "crates/crm/Cargo.toml"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/company_metadata_resolver.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/outbound/apollo_resolver.rs"
  - "crates/crm/src/outbound/apollo_resolver/test.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/domain_directory.rs"
  - "crates/crm/src/outbound/no_op_resolver.rs"
  - "crates/crm/src/outbound/unfurl_resolver.rs"
  - "crates/macro_db_client/migrations/20261021155020_crm_domain_directory_pending_enrichment.sql"
  - "crates/macro_db_client/migrations/20261021170901_crm_domain_directory_pending_index.sql"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/crm_enrichment_worker.rs"
  - "services/email_service/src/lib.rs"
  - "services/email_service/src/pubsub/context.rs"
severity: user-facing
source: enriched
---

# fix(crm): keep unresolved company domains pending and enrich them later

[#8449](https://github.com/macro-inc/macro/pull/8449), merged 2026-10-21.

## Symptom

CRM companies could stay labeled with bare domains and no logos after an enrichment attempt returned no data.

## Root cause

The shared `crm_domain_directory` cache treated unavailable resolution as a resolved empty entry. First-write-wins behavior prevented later enrichment.

## Fix

`CompanyMetadataResolver` distinguishes unavailable lookups from resolved answers. The CRM service stores unavailable domains as pending, and the email worker retries them in bounded batches with backoff.

## How it was found

The PR body reports inspecting empty directory entries for tracked domains.

## Prevention

`apollo_resolver/test.rs`, `companies_repo/test/domain_directory.rs`, and `crm/src/domain/service/test.rs` cover outcome handling and pending directory entries.

## Prior art

None found.

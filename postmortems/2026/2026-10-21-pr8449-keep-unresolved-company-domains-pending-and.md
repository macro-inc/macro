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
source: backfilled
---

# fix(crm): keep unresolved company domains pending and enrich them later

[#8449](https://github.com/macro-inc/macro/pull/8449), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

CRM company names and logos come from `crm_domain_directory`, a cache shared by all teams and keyed by domain. Entries were first-write-wins and never retried, so any resolve that came back empty stayed empty forever. Manual, API, and agent company creation run in binaries wired with `NoOpCompanyMetadataResolver` (DSS, MCP, agent tools), so they always wrote an empty entry. Every team that later tracked that domain then showed the bare domain with no logo, because populate's enrichment only ran when no entry existed. Apollo rate limits, timeouts, a missing key, and unfurl failures were cached empty the same way.

In dev, 994 of 2,779 directory entries are empty, and 963 of those belong to domains a team still tracks. Only 3 of the 963 come from manually created companies; the rest are populate-time failures or no-matches. Production counts are unmeasured.

## Fix

```
create (DSS / MCP / agent tools)          populate (email pubsub workers)
        │ no-op resolver                          │ Apollo or unfurl
        ▼                                         ▼
  Unavailable ──► pending entry          Resolved ──► resolved entry (first write wins)
                 (enriched_at NULL)      Unavailable ──► pending entry
                        │
                        ▼  every 60 s, email pubsub workers
         claim ≤10 pending entries of tracked domains (SKIP LOCKED, attempt += 1)
                        │
               resolve ─┴─ Resolved ──► fill the entry, stamp enriched_at
                         └ Unavailable ──► stays pending; retried after 6 h, at most 5 attempts
```

Team-specific names are unaffected. A manual or renamed company keeps `crm_companies.custom_name`, which every read path COALESCEs over the directory name, and enrichment only writes directory entries.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

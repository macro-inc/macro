---
pr: 1335
title: "fix(crm): re-resolve company names stored from page titles"
date: 2026-12-12
area: "crm"
crates:
  - "crm_cli"
  - "crm_outbound"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-3fa8e1acaaac1fe958a500ced5e4c2e93631345c7b6f5a04c87bb4befee96cd2.json"
  - ".sqlx/query-5d83b6114429b26598494a8e1a73d07371a36540d17b06fd719f76957515e237.json"
  - ".sqlx/query-524d1de4ecde823842c6a824f4068c010941c8e7afb5f5679d49bed028f6d0c4.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/databases/crm/AGENTS.md"
  - "crates/databases/crm/cli/AGENTS.md"
  - "crates/databases/crm/cli/CLAUDE.md"
  - "crates/databases/crm/cli/Cargo.toml"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/core.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/core/test.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/inbound.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/inbound/test.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/main.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound/apply_names.sql"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound/name_page.sql"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound/test.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "docs/runbooks/crm-company-name-reresolve.md"
  - "postmortems/2026/2026-12-12-pr1335-re-resolve-company-names-stored-from-page-titles.md"
severity: user-facing
source: written
---

# fix(crm): re-resolve company names stored from page titles

[#1335](https://github.com/macro-inc/macro-internal/pull/1335).

## Symptom

Companies first seen before the resolver fix kept names taken from their
website's page title, such as "Welcome to Acme" or "Acme – Tools for builders",
in lists, records, pickers and mentions. New companies were named correctly.

## Root cause

The domain directory is first write wins: the resolver fills a domain's name
once (`upsert_domain_metadata` only writes while `enriched_at IS NULL`) and a
resolved row is never resolved again. #556 changed the rules for new domains
only and deliberately left stored names alone, so every name resolved under
the old page-title rules stayed as stored.

## Fix

An operator CLI, `crm_reresolve_company_names` in the new `crm_cli` crate,
re-resolves the directory names that companies with no custom name show,
through the same resolver the email workers use. A dry run reads the read
replica on a read-only session, fetches at a bounded rate, and writes a plan
file outside the checkout; its report shows counts and masked shapes only.
`--execute` stores exactly the rows of reviewed plans, each only while the
directory row still holds the planned domain and old name. A stored name
today's rules refuse ("Index of /", "Default") is cleared when the site gives
no usable name or cannot be fetched, so the company shows its domain like any
company whose site never gave a name; a name that spells the domain's brand
is never cleared, `--execute` checks every clear against its own rules again,
and clears are counted apart from changes in both summaries and the
confirmation. Names an Apollo enrichment curated, and new names with no
letter or digit or with control characters, are left out. The write
publishes no events, like the resolver's own fills; readers join the
directory at read time.

## How it was found

While fixing #556: a read-only inspection of dev found most companies named
from their website carried page-title text, and #556 left stored names as
they were.

## Prevention

`outbound/test.rs` proves a dry run over its real session options cannot write
(every field unchanged with a resolver that renames everything; an `UPDATE`
through the same pool fails with 25006), pins the selection to automatic names
of primary domains, and checks that the write, clears included, skips rows
that moved. Core tests cover pacing, resume points, classification, masking,
when a refused stored name is cleared (and only for the domain it was refused
on), and plan rows that mix a clear with a new name or clear a name the rules
accept.
The runbook makes a 1,000-row pilot and an approved dry run the steps before
any write.

## Prior art

- [#556](https://github.com/macro-inc/macro-internal/pull/556): the resolver
  fix; it left stored directory names unchanged, which this closes.
- [#8449](https://github.com/macro-inc/macro/pull/8449): the directory is
  first write wins, so a rule change reaches only new or pending rows.
- [#739](https://github.com/macro-inc/macro-internal/pull/739): the first real
  run of an operator CLI failed on a missing rustls provider and on primaries
  closed to outside the VPC; this CLI installs the provider and takes
  `--tunnel-port` with the loopback check from the start.
- [#10214](https://github.com/macro-inc/macro/pull/10214): a CRM backfill held
  connections queued on a lock while scanning; here the slow work (fetching)
  happens in the dry run, and the write is short primary-key batches with a
  lock timeout.
- [#12735](https://github.com/macro-inc/macro/pull/12735): backfills need a
  bound to run in slices; this one pages by id with `--max-batches` and
  `--after`.

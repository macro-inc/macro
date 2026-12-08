---
pr: 12767
title: "fix(crm): match a website address in a Companies search by its host"
date: 2026-12-01
area: "crm"
crates:
  - "crm"
  - "docs"
  - "graphql_soup_filter_input"
  - "item_filters"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain.rs"
  - "crates/crm/src/domain/company_search.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/toolset/list_companies.rs"
  - "crates/crm/src/inbound/toolset/test.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/item_filters/src/ast/crm_company.rs"
  - "docs/agent-guide/crm.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(crm): match a website address in a Companies search by its host

[#12767](https://github.com/macro-inc/macro/pull/12767), merged 2026-12-01.

## Symptom

Pasting a website URL into Companies search could miss the company that owned the domain.

## Root cause

The CRM listing compared the raw input against names and bare stored domains.

## Fix

The service normalizes address-like input to its host in `company_search.rs` while preserving ordinary names. The agent `ListCompanies` tool uses the same normalization for its in-memory filter.

## How it was found

_not recorded_

## Prevention

`crm/src/domain/service/test.rs` and `crm/src/inbound/toolset/test.rs` cover website search through both paths.

## Prior art

- [#12734](https://github.com/macro-inc/macro/pull/12734): Moved Companies search into the current sorted listing behavior.

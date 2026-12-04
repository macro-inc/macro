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
source: backfilled
---

# fix(crm): match a website address in a Companies search by its host

[#12767](https://github.com/macro-inc/macro/pull/12767), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Since the Companies search moved to the CRM company listing, it matches the text against each company's stored name and bare domains (`example.com`). Typing or pasting a website address such as `www.example.com` or `https://example.com/pricing` therefore finds nothing.

## Fix

The CRM service now narrows the search text before it reaches the listing (`crates/crm/src/domain/company_search.rs`, called from `CrmServiceImpl::list_companies_for_soup`). Every caller passes through that method, so the web app, the SDK and agents all get the change.

- A scheme (`https://`, `HTTP://`) and a leading `www.` are dropped, case-insensitively.
- A path, query or fragment (`/pricing`, `?ref=ad`, `#plans`) is cut when the text reads as an address: it had a scheme or `www.`, or its first word contains a dot. Names with a slash or question mark, such as `Acme / Partners` or `Who?`, are searched as typed.
- Text that is empty after trimming, such as `https://` alone or spaces, means no search, so the full list shows.

The agent `ListCompanies` tool filters the companies it fetched in memory rather than through the listing's `search`; it now builds its needle with the same function (`retain_search`), so a pasted URL works there too.

The listing SQL is unchanged. The normalized text goes into the same `$9`/`$10` parameter, so query cost is unchanged.

## How it was found

_not recorded_

## Prevention

`domain::service::test::company_search_matches_a_website_address_by_its_host` runs the service with a recording repository: addresses with a scheme, `www.`, a path, a query and mixed case, plain names with `/` and `?`, and blank text. It fails on main, where the repository receives the raw text. `inbound::toolset::test::list_companies_search_matches_a_pasted_website_by_its_host` does the same for the tool's filter and fails without the change.

## Prior art

_not recorded_

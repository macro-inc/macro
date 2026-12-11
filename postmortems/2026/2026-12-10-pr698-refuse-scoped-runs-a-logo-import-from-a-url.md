---
pr: 698
title: "fix(crm): refuse scoped runs a logo import from a URL"
date: 2026-12-10
area: "crm"
crates:
  - "agent_attribution"
  - "crm_core"
  - "crm_inbound"
  - "agent_harness_service"
  - "graphql_crm"
  - "@macro-inc/sdk"
paths:
  - "crates/databases/crm/core/Cargo.toml"
  - "crates/databases/crm/core/src/company_logo.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/graphql/graphql_crm/src/mutations.rs"
  - "crates/platform/telemetry/agent_correlation/AGENTS.md"
  - "crates/types/models/agent_attribution/AGENTS.md"
  - "crates/types/models/agent_attribution/src/context.rs"
  - "crates/types/models/agent_attribution/src/context/test.rs"
  - "crates/types/models/agent_attribution/src/scope.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/src/entities/crm/company.ts"
  - "postmortems/2026/2026-12-10-pr698-refuse-scoped-runs-a-logo-import-from-a-url.md"
  - "services/agent_harness_service/src/code_mode/test.rs"
severity: user-facing
source: written
---

# fix(crm): refuse scoped runs a logo import from a URL

[#698](https://github.com/macro-inc/macro-internal/pull/698).

## Symptom

A program whose credential signs a scope that should reach nobody
(`no_send`, or an artifact page's `artifact_use`) could make Macro's servers
request any URL it chose, with data in the URL, by setting a CRM company logo
with `source: "public_url"` (`company.setLogoFromUrl(url)` in the SDK).

## Root cause

Scopes are enforced by method and path: `SessionScope::allows` refuses the
routes in `SENDS`, and `/web/fetch` is there because a server fetch carries
what its URL holds to a host the caller names. `PUT /crm/companies/{id}/logo`
is not a send for its `file` and `automatic` sources, so it was left off the
list, but its `public_url` source has the CRM service fetch the URL with the
internal API key (through the unfurl service's `/proxy`, now the image
proxy's fetcher). The request reached the named host before any image check
could fail, and the proxy's own refusal of signed scopes can't see the
caller behind an internal key. Nothing below the path check looked at the
scope.

## Fix

`SessionScope::allows_url_fetches` (false for every scope) and
`agent_attribution::context::may_fetch_urls` name the rule, and the CRM
domain service refuses `CompanyLogoUpdate::PublicUrl` under any scope before
the fetch, with 403 `LogoUrlImportRefused`. The check sits in the domain so
the HTTP route and the agent tool share it. Uploads and resets fetch nothing
and keep working for scoped runs.

## How it was found

Code reading while closing the URL-fetching proxies to scoped credentials:
this route reaches the same fetch from inside a service, where that refusal
can't see the caller's scope.

## Prevention

`crm_core` `a_scoped_run_imports_no_logo_from_a_url` fails without the check
(the fake image port records that a fetch started).
`agent_attribution` `a_scoped_request_fetches_no_url` holds every scope to it,
and the harness's `a_scoped_run_sets_company_logos_only_from_uploads` pins the
route inside `no_send` and `artifact_use` by path, with the body check as the
guard. The correlation guide now says a body field that makes the server fetch
a URL checks `may_fetch_urls`.

## Prior art

- [#11024](https://github.com/macro-inc/macro/pull/11024) `postmortems/2026/2026-11-17-pr11024-gate-web-and-help-tools-in-scoped-sessions.md`: scoped runs were let reach the web through tools until web fetch and search routes joined the scope lists; this is the same leak through a service-side fetch.
- [#11058](https://github.com/macro-inc/macro/pull/11058) `postmortems/2026/2026-11-17-pr11058-give-a-routine-dry-run-a-token-that-can-t-write.md`: restrictions held only outside the server don't hold; enforce on the credential where the request lands.

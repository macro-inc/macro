# connect_site

## What it is

Macro Connect's public site: the one page layout every Connect page renders
through (`render::page` for site pages, `render::bare` for connect flows), the
homepage, policies, `/catalog`, the assets under `pages/`, and the security
headers layer over every response.

## Scope

- Owns: `pages/**`, `render`, `inbound::{site_router, security}`.
- Not here: the catalog's data → `connect_connections::inbound::catalog_entries`,
  which the server builds once and hands over in `SiteState`.

## Boundaries

- Depends on `connect_client` only; contexts that render pages depend on it.

## Gotchas

- Pages load only what Connect serves itself (`security::PAGE_CSP`): no inline
  script or style.
- `pages/privacy.html` must disclose every live Google app's scopes; a test in
  `render/test.rs` fails until it does.

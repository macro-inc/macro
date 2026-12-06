# connect_site

## What it is

Macro Connect's public site: the one page layout every Connect page renders
through (`render::page` for site pages, `render::bare` for connect flows), the
homepage, policies, `/catalog`, the assets under `pages/`, and the security
headers layer over every response.

## Scope

- Owns: `pages/**`, `templates/**`, `render`, `inbound::{site_router,
  security}`.
- Presentation only: no domain and no ports.
- Not here: the catalog's data → `connect_connections::inbound::catalog_entries`,
  which the server builds once and hands over in `SiteState`.

## Boundaries

- Depends on `connect_client`, and `askama` for its templates; contexts that
  render pages depend on it.
- `render`'s public functions (`page`, `page_with_copy`, `prose`, `bare`,
  `onward`, `home`, `llms`, `connected`, `version`, `icon_version`,
  `html_escape`, `catalog::render`, `filters`,
  `render_template`) are used by `connect_accounts`, `connect_admin`,
  `connect_connections` and `connect_api_connectors`: keep their signatures.

## Gotchas

- `pages/` holds files served or embedded verbatim; `templates/` holds askama
  sources (the layouts) and the catalog intro. askama drops one trailing
  newline from a template file, so a template whose output ends in a newline
  ends in a blank line.
- Escape template values with `filters::text` or `filters::attr` (the same
  bytes as `html_escape`'s calls); askama's own escaper writes `&#34;` and
  `&#39;` where these write `&quot;` and nothing.
- Page output is pinned byte for byte: snapshots in `snapshots/` (insta,
  `INSTA_UPDATE=always cargo nextest run -p connect_site`, then read the diff)
  and `dump_pages` in `connect_server`, whose output must not change on a
  refactor.
- Pages load only what Connect serves itself (`security::PAGE_CSP`): no inline
  script or style.
- `pages/privacy.html` must disclose every live Google app's scopes; a test in
  `render/test.rs` fails until it does.

# search_service_client

## What it is

Part of the Search feature: an HTTP client for the internal search API
(`crates/search_service`'s router, mounted by `document_storage_service` under
`/internal/search`), authenticated with the internal API key header instead of a
user JWT.

## Start here

- `src/lib.rs`: `SearchServiceClient::new` sets `INTERNAL_API_KEY_HEADER` on
  every request; `with_trace_headers` adds the current trace context so the
  search joins the caller's trace.
- `src/search_unified.rs`, `src/search_channel_name.rs`: one file per endpoint.
- `src/constants.rs`: header names, including the acting user header.

## Scope

- Owns: typed calls into the internal search API.
- Not here: the search implementation and its index → `crates/search_service`.

## Boundaries

- Depends on: `models_search` (request and response types),
  `macro_tower_layers` (trace propagation).
- Used by: `ai_tools`, `skills`, `agent_harness_service`.

## Recipes

- Add an endpoint: route and types in `crates/search_service/src/api.rs` and
  `crates/search_service/src/openapi.rs` → a new `src/<endpoint>.rs` here on
  `SearchServiceClient`, sending through `with_trace_headers`.

## Checks

- `cargo test -p search_service_client` (`SQLX_OFFLINE` unset).

## Related

- [crates/search_service/AGENTS.md](../search_service/AGENTS.md) ·
  Rules: `.agents/rules/config-and-service-urls.md`

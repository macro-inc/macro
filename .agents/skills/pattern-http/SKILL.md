---
name: pattern-http
description: "How HTTP APIs are served and called in the Rust backend here — axum routers in a crate's inbound module, extractors, typed errors to status codes, utoipa OpenAPI and generated clients, and outbound HTTP clients to other services or providers. Load before adding or changing an endpoint, router, request/response type, status mapping, or an HTTP client."
---

# HTTP pattern

The step-by-step walkthrough is
[add-http-endpoint](../../../docs/guides/add-http-endpoint.md); follow it for
any new endpoint. This skill is the shape to keep in mind.

## Role model

`crates/comms/channel_labels/inbound/src/axum_router.rs`: handlers in the owning
crate, `State` for services, a policy extractor and an access extractor, one
domain call each, and domain errors mapped by `IntoResponse`, with utoipa paths.

Don't copy: handlers under `services/<svc>/src/api/` (older services; extend
them in place, don't add new ones there).

## Serving

- **Where.** Handlers live in the owning family's inbound package
  (`inbound/src/axum_router.rs`) and call one domain service method
  ([pattern-hex](../pattern-hex/SKILL.md)). The service's
  composition root nests the router (DSS: `services/document_storage_service/src/api.rs`).
  Older services keep handlers in `services/<svc>/src/api/`; extend those in place.
- **Inputs.** Services via `State`, never `Extension` (CS-30). Caller via
  `MacroAuthorizationExtractor<_, Policy>`, entity access via an access extractor
  ([pattern-permissions](../pattern-permissions/SKILL.md)). Paths use axum 0.8
  `/{id}` syntax.
- **Errors.** The domain returns a `thiserror` enum (CS-56); the inbound module
  implements `IntoResponse` for it. Expected states are 4xx (missing 404, refused
  401/403, not connected 409); provider outages are
  `upstream_error::UpstreamError` → 502/503 (CS-19). 500 bodies never echo
  internal text.
- **Spans.** `#[tracing::instrument(err, skip_all)]` on handlers;
  `macro_tower_layers::MacroRequestIdAndTracingLayer` already opens the request
  span and adopts `traceparent`. Expected 4xx are not ERROR logs.
- **OpenAPI.** `#[utoipa::path]` with a unique `operation_id`, the path as the
  service serves it (no gateway prefix), every status; `ToSchema` / `IntoParams`
  on the types themselves (CS-69); register paths and schemas in the service's
  `swagger.rs`. Then `bun run gen-api <service>` in `apps/web` and
  `just update-generated` in `packages/sdk`; commit the generated files.
- **Compatibility.** Old web, iOS, SDK, and MCP clients keep calling. Add
  optional fields; never rename or remove in place. Siblings share one DTO shape
  (CS-35), casing matches siblings.

Copy `crates/comms/channel_labels/inbound/src/axum_router.rs` (new router, mounted in
DSS) or `get_github_pull_request_handler` in
`crates/integrations/github_pull_requests/inbound/src/axum_router.rs` (one access-checked read).

## Calling another service or a provider

- An outbound adapter implements a domain port. For a Macro service, reuse its
  client crate (`sync_service_client`, `email_service_client`,
  `connection_gateway_client`, `document_storage_service_client`,
  `search_service_client`, `static_file_service_client`) or add one beside them.
- Build one `reqwest::Client` with a timeout in the constructor and keep it;
  base URL from `service_urls`; call
  `macro_tower_layers::inject_trace_headers` on every request (CS-62).
- Authenticate service-to-service with `macro_auth::InternalApiKey` (or a
  narrowly scoped minted token, CS-37), never the user's forwarded JWT.
- Classify provider failures into `UpstreamError` in the adapter; a rate-limited
  provider needs a fallback or retry story (CS-20).

## Gotchas

- An unregistered handler serves traffic but reaches no client; a route can also
  be merged but never mounted. Check both.
- Never put a secret in a path; it lands in access logs and traces.
- Ids that can exceed 2^53 are strings on the wire.
- Mutations a dropped connection must not cancel use
  `macro_middleware::connection_drop_prevention_handler`.
- After `Cargo.toml` changes, `just hakari` and commit `crates/workspace_hack`
  (CS-67).

## Test

Domain behaviour is tested at the service with fakes; handlers get a router
test only for status mapping and extraction (build the router with fake
services and drive it with `tower::ServiceExt::oneshot`). HTTP clients are
tested against `wiremock`. Generated-code drift is caught by CI's *Generated
Code Check*; run the regeneration locally before pushing. A new endpoint also
needs the SDK: [`add-sdk-endpoint`](../add-sdk-endpoint/SKILL.md).

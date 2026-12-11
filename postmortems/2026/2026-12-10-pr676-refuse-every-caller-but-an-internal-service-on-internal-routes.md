---
pr: 676
title: "fix(auth): refuse every caller but an internal service on internal routes"
date: 2026-12-10
area: "auth"
crates:
  - "macro_authorization_inbound"
  - "document_storage_service"
  - "convert_service"
  - "search_processing_service"
  - "authentication_service"
  - "connection_gateway"
paths:
  - ".agents/rules/rust/security.md"
  - "crates/platform/auth/macro_authorization/inbound/AGENTS.md"
  - "crates/platform/auth/macro_authorization/inbound/src/axum.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/route_guard.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/lib.rs"
  - "postmortems/2026/2026-12-10-pr676-refuse-every-caller-but-an-internal-service-on-internal-routes.md"
  - "rules/ast-grep-tests/__snapshots__/rust-internal-routes-require-internal-snapshot.yml"
  - "rules/ast-grep-tests/rust-internal-routes-require-internal-test.yml"
  - "rules/ast-grep/rust-internal-routes-require-internal.yml"
  - "services/authentication_service/src/api.rs"
  - "services/connection_gateway_service/src/api.rs"
  - "services/connection_gateway_service/src/api/entities.rs"
  - "services/connection_gateway_service/src/api/message.rs"
  - "services/connection_gateway_service/src/api/test.rs"
  - "services/convert_service/src/api.rs"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/internal.rs"
  - "services/search_processing_service/src/api.rs"
  - "services/static_file_service/src/api.rs"
severity: user-facing
source: written
---

# fix(auth): refuse every caller but an internal service on internal routes

[#676](https://github.com/macro-inc/macro-internal/pull/676).

## Symptom

Requests to internal routes through the public gateway, without the internal
key or with a wrong one, got answers that depended on the id in the path: on
DSS a missing document answered 404 and an existing one 401, and a missing
thread on `/internal/threads/{id}/access_level` answered 500. A wrong method
answered 405.

## Root cause

Every service URL resolves to the public gateway, so `/internal` routes are on
the internet, but each was guarded only by its handler's extractor. Route
middleware runs before a handler's extractors: `ensure_document_exists` and
`ensure_thread_exists` read the path's id from the database first and answered
for it. Nothing marked a tree as internal-only, so handlers there that take
`UserOrInternal` or `DocumentAccessExtractor` (document text, permissions,
access level, history, items) admitted a user's credential too, and a handler
added without an extractor would have been open.

## Fix

`macro_authorization_inbound::require_internal` is a router layer that runs the
`InternalOnly` extractor before anything else on the routes it wraps: 401
without a valid internal key, 403 for another kind of credential, 400 for
conflicting credentials, whatever the path names or the method. It is the last
`.layer` on the `/internal` trees of DSS (with its notification, GitHub and
sync routers), convert, search processing and authentication, and on the
connection gateway's `/message` and `/track` routes. Handlers keep their own
extractors. Static file service's `/internal` is its public file router again,
which admits signed-in people by design, so it is left as is.

A path under a guarded tree that names no route still gets the service's 404
without a key, as axum answers it from the outer router. That answer does not
depend on an id; it tells a caller only which route shapes exist. Mounting the
tree as a service would close it, but the request span would lose the matched
route. Taking internal routes off the public gateway closes it.

## How it was found

Request logs showed internal routes answering requests without a valid key
differently depending on the id in the path.

## Prevention

Tests in `macro_authorization_inbound` show a guarded route, mounted at the
root and under a prefix, refusing missing, wrong and user credentials, and
wrong methods, without its id-loading middleware running, and letting either
internal key header through; another pins the unknown-path 404. The
connection gateway tests now mount its real internal routes and check that
other unknown paths still answer 404. The ast-grep rule
`rust-internal-routes-require-internal` (error) fails on a `.nest("/internal",
..)` whose router does not end in `.layer(require_internal(..))`; it flagged
all five `/internal` trees before this change. Rule CS-76 records the
convention.

## Prior art

- [#7899](https://github.com/macro-inc/macro/pull/7899) added
  `ensure_document_exists` to internal DSS routes so their handlers had the
  document; that put the id lookup ahead of authentication.
- #513 (`feat(dss): switch internal cleanup and search calls to mTLS gRPC`)
  moved two internal callers off public HTTP; the other internal routes stayed
  on the gateway.

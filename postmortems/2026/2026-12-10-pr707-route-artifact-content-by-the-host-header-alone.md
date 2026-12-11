---
pr: 707
title: "fix(artifacts): route artifact content by the Host header alone"
date: 2026-12-10
area: "artifacts"
crates:
  - "artifacts_inbound"
  - "document_storage_service"
paths:
  - "crates/documents/artifacts/AGENTS.md"
  - "crates/documents/artifacts/inbound/src/content_router.rs"
  - "crates/documents/artifacts/inbound/src/content_router/test.rs"
  - "docs/architecture/artifacts.md"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/artifact_host_test.rs"
severity: user-facing
source: written
---

# fix(artifacts): route artifact content by the Host header alone

[#707](https://github.com/macro-inc/macro-internal/pull/707).

## Symptom

An HTTP/1.1 request with an absolute-form request line could be routed by the
load balancer on its `Host` header to one router while DSS picked another: a
content-host request whose URI named another host reached the whole DSS API at
its root paths, and an API-host request whose URI named a content host was
served artifact content.

## Root cause

`content_router::request_host` preferred the URI authority over the `Host`
header. The load balancer routes on `Host`, and hyper fills the URI authority
from an absolute-form request line, so the two could disagree and DSS's
dispatch (`serve_artifact_content_by_host`) followed the one the load balancer
ignored.

## Fix

`request_host` now takes the host from the `Host` header alone and returns
`AmbiguousHost` (400, `no-store`) when a URI authority names a different host
and either of the two is a content host, when there are several or unreadable
`Host` headers, or when an HTTP/1 request has an authority and no `Host`. HTTP/2, which carries its host only in
`:authority`, falls back to it when `Host` is absent. The dispatch moved into
`content_router::serve_or`, which DSS calls, so a content host never reaches
the API whatever the URI says.

## How it was found

Code reading of the content-host dispatch.

## Prevention

Tests in `artifacts_inbound` cover the host rules and `serve_or` in both
directions (authority mismatch either way, matching authority, missing `Host`
on HTTP/1.1 and HTTP/2); a DSS test runs the same cases through
`serve_artifact_content_by_host` over `mount_routes`, at root and `/dss` paths.

## Prior art

[#417](https://github.com/macro-inc/macro-internal/pull/417): introduced the content router and host dispatch with the authority-first host; this corrects that choice.

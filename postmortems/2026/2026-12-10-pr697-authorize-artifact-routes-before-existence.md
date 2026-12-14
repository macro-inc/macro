---
pr: 697
title: "fix(artifacts): authorize artifact routes before checking existence"
date: 2026-12-10
area: "artifacts"
crates:
  - "artifacts_inbound"
paths:
  - "Cargo.lock"
  - "crates/documents/artifacts/inbound/Cargo.toml"
  - "crates/documents/artifacts/inbound/src/axum_router.rs"
  - "crates/documents/artifacts/inbound/src/axum_router/test.rs"
  - "docs/architecture/artifacts.md"
  - "postmortems/2026/2026-12-10-pr697-authorize-artifact-routes-before-existence.md"
severity: user-facing
source: written
---

# fix(artifacts): authorize artifact routes before checking existence

[#697](https://github.com/macro-inc/macro-internal/pull/697).

## Symptom

The `/artifacts/{document_id}` routes answered 404 for an id with no document
or a document that is not an artifact, and 401 for an artifact the caller
can't open, to any caller including one with no credential. Anyone could tell
which ids exist and which of them are artifacts.

## Root cause

`load_artifact_document` is route middleware, and Axum runs route middleware
before the handler's `DocumentAccessExtractor`, where authentication and
access happen. The middleware answered "artifact not found" itself whenever
the document was missing or of another type, so that answer came before any
credential was read. The version handlers had the same ordering problem one
level down: `Path<VersionPath>` came before the access extractor, so a
`{number}` that isn't a `u32` got 400 before authentication, but only for a
real artifact.

## Fix

The middleware no longer answers "not found" on its own. A missing document
goes through `entity_access_inbound::missing_document` (added for the
document routes in #670): rejected credentials get their rejection, internal
callers get 404, and everyone else gets the answer a private document gives.
A document that is not an artifact is run through `DocumentAccessExtractor`
first: a caller who can open it learns it isn't an artifact (404), anyone else
gets the private-document rejection. The version handlers now take the
access extractor before `Path<VersionPath>`.

## How it was found

Code reading of route layering in document storage, following #670.

## Prevention

`artifacts_inbound` router tests send every document route as anonymous,
signed-in, rejected-credential, bot and scoped account-manager callers and
assert a missing id, a non-artifact document and a task answer byte for byte as a private artifact, including
on version paths that don't parse; others
assert internal callers still get 404 for a missing id, a viewer of a
non-artifact document gets 404, and the owner still reaches the use case.

## Prior art

- [postmortems/2026/2026-12-10-pr670-authorize-document-and-thread-routes-before-existence.md](2026-12-10-pr670-authorize-document-and-thread-routes-before-existence.md):
  same root cause on the document and thread routes; this change reuses its
  `missing_document` so artifact routes answer the same way.
- [postmortems/2026/2026-11-20-pr11531-bound-git-processes-close-the-existence-oracle.md](2026-11-20-pr11531-bound-git-processes-close-the-existence-oracle.md):
  same class of existence oracle, fixed by answering unauthorized callers alike.

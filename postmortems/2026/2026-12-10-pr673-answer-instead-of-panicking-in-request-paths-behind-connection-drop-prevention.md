---
pr: 673
title: "fix(http): answer instead of panicking in request paths behind connection_drop_prevention"
date: 2026-12-10
area: "http"
crates:
  - "macro_middleware"
  - "document_storage_service"
  - "search_processing_service"
paths:
  - "Cargo.lock"
  - "crates/platform/http/macro_middleware/AGENTS.md"
  - "crates/platform/http/macro_middleware/Cargo.toml"
  - "crates/platform/http/macro_middleware/src/lib.rs"
  - "crates/platform/http/macro_middleware/src/test.rs"
  - "deny.toml"
  - "postmortems/2026/2026-12-10-pr673-answer-instead-of-panicking-in-request-paths-behind-connection-drop-prevention.md"
  - "services/document_storage_service/src/api.rs"
  - "services/search_processing_service/src/api/internal/delete_document.rs"
  - "services/search_processing_service/src/api/internal/delete_document/test.rs"
severity: user-facing
source: written
---

# fix(http): answer instead of panicking in request paths behind connection_drop_prevention

[#673](https://github.com/macro-inc/macro-internal/pull/673).

## Symptom

`DELETE /internal/delete/{document_id}` on the search processing service removed the document from the index and then dropped the connection without an answer. Behind the load balancer that shows as a 502. Any mutation handler panic behind `connection_drop_prevention_handler` ended the same way, reported as a panic in the middleware instead of in the handler.

## Root cause

The delete handler ended in `todo!()` after its OpenSearch call, so every call panicked, and it had done so since the file was added. `connection_drop_prevention_handler`, and its copy in the document storage service's `/projects` upload wrapper, `.unwrap()`ed the spawned task's `JoinError`. That turned a handler panic into a second panic and a task cancelled at shutdown into a panic.

## Fix

The delete handler answers 204 on success and 500 when OpenSearch refuses. The middleware answers 503 for a cancelled task and resumes a handler panic with its original payload: it is not recovered, per CS-57. It also runs the task inside the request's span. The upload wrapper calls the middleware instead of keeping its own copy.

## How it was found

Code reading while looking for request paths that end in a panic and a 502.

## Prevention

`delete_document/test.rs` runs the handler's index call against a stand-in OpenSearch and fails on the old `todo!()`. `macro_middleware/src/test.rs` checks that a panic keeps its own payload and that the task runs inside the request span; both tests fail on the old unwrap. CS-57 already bans reachable panics. The rest of the gap is review, with the remaining `todo!()`/`unimplemented!` sites listed as follow-ups in the PR.

## Prior art

- [#13933](https://github.com/macro-inc/macro/pull/13933): `simple_save` panicked on Docx and PDF; it was changed to refuse with a typed error, the same CS-57 remedy.
- [#4647](https://github.com/macro-inc/macro/pull/4647): `html2text` panics crashed search indexing workers; the panic sites in the search pipeline were removed.
- [#8948](https://github.com/macro-inc/macro/pull/8948): the SQL engine and tools returned errors instead of panicking on reachable states.

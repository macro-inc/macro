---
pr: 717
title: "fix(agent-permissions): refuse gated document requests that name no handle"
date: 2026-12-10
area: "agent-permissions"
crates:
  - "agent_permissions_core"
  - "agent_permissions_inbound"
  - "code_execution_outbound"
  - "macro_authorization_outbound"
paths:
  - "Cargo.lock"
  - "crates/ai/code_mode/agent_permissions/AGENTS.md"
  - "crates/ai/code_mode/agent_permissions/core/src/handle.rs"
  - "crates/ai/code_mode/agent_permissions/core/src/handle/test.rs"
  - "crates/ai/code_mode/agent_permissions/inbound/Cargo.toml"
  - "crates/ai/code_mode/agent_permissions/inbound/src/handle_check.rs"
  - "crates/ai/code_mode/agent_permissions/inbound/src/handle_check/test.rs"
  - "crates/ai/code_mode/code_execution/outbound/README.md"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/backstop.mjs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/test/backstop.rs"
  - "crates/platform/auth/macro_authorization/outbound/Cargo.toml"
  - "crates/platform/auth/macro_authorization/outbound/src/macro_auth.rs"
  - "crates/platform/auth/macro_authorization/outbound/src/macro_auth/test.rs"
  - "crates/platform/auth/macro_authorization/outbound/tests/permission_gated.rs"
  - "docs/architecture/agent-permissions-gate.md"
  - "postmortems/2026/2026-12-10-pr717-refuse-gated-document-requests-that-name-no-handle.md"
severity: user-facing
source: written
---

# fix(agent-permissions): refuse gated document requests that name no handle

[#717](https://github.com/macro-inc/macro-internal/pull/717).

## Symptom

A permission-gated run's request on a `/documents/{document_id}` route was
checked against the document's real type only when it carried
`x-macro-sdk-receiver`. A request without that header, or with a class
outside the document family or another id, went through unchecked.

## Root cause

`refuse_mismatched_handles` treated the header as opt-in: it returned early
when the header was missing and passed any header it couldn't use. The
header is written by the run's own runtime, so the check trusted the caller
to ask for it. Two SDK paths also sent nothing usable: `DocumentVersion`
has a numeric id, so its reads carried no header, and an `Artifact` handle's
class wasn't in the document family, so it was never checked.

## Fix

For a gated credential on a route with a `document_id` parameter, the layer
now requires a document-family handle naming that id and answers 403
otherwise, before any lookup. Routes without the parameter, ungated callers
and the `Allow` policy are unchanged, and a failed lookup still answers 503.
A gated request whose document id isn't text is refused too. `Artifact`
counts as a `Document` handle, and the runtime backstop names a
`DocumentVersion`'s document handle for its requests. Since the layer now
asks on every document request, the validator reads `permission_gated`
unverified first and verifies only tokens that claim it.

## How it was found

Code reading.

## Prevention

`handle_check/test.rs` covers missing, unparseable, foreign-class and
other-id headers on document and version routes, static routes, ungated
callers, `Allow`, artifacts and the 503 path. The Deno backstop test
`every_document_request_names_its_documents_handle` checks that versions,
canvases and artifacts send the header the layer now requires. The
validator's tests check that a forged claim isn't gated and a signed one
still is.

## Prior art

None found (postmortems and history for `handle_check`, `sdk-receiver`,
`permission_gated`, `backstop`).

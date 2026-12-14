---
pr: 678
title: "fix(auth): refuse outside callers on internal routes declared one at a time"
date: 2026-12-10
area: "auth"
crates:
  - "agent_session_inbound"
  - "agent_git_inbound"
  - "hosted_runtimes_inbound"
  - "integrations_inbound"
  - "teammates_control_inbound"
  - "agent_harness_service"
paths:
  - ".agents/rules/rust/security.md"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/owned_purge.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/tool_actions.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/tool_actions.rs"
  - "crates/ai/sessions/agent_session/inbound/src/coding_agents.rs"
  - "crates/ai/sessions/agent_session/inbound/src/coding_agents/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/notifications.rs"
  - "crates/ai/teammates/agent_git/inbound/src/http/migrations.rs"
  - "crates/ai/teammates/agent_git/inbound/src/http.rs"
  - "crates/ai/teammates/hosted_runtimes/inbound/src/operator_router.rs"
  - "crates/ai/teammates/hosted_runtimes/inbound/src/operator_router/test.rs"
  - "crates/ai/teammates/teammates_control/inbound/src/admin_router.rs"
  - "crates/integrations/integrations/inbound/src/catalog_admin.rs"
  - "crates/integrations/integrations/inbound/src/catalog_admin/test.rs"
  - "crates/integrations/integrations/inbound/src/axum_router.rs"
  - "crates/integrations/integrations/inbound/src/axum_router/test.rs"
  - "docs/guides/add-http-endpoint.md"
  - "postmortems/2026/2026-12-10-pr678-refuse-outside-callers-on-internal-routes-declared-one-at-a-time.md"
  - "rules/ast-grep/rust-internal-routes-require-internal.yml"
  - "rules/ast-grep-tests/rust-internal-routes-require-internal-test.yml"
  - "rules/ast-grep-tests/__snapshots__/rust-internal-routes-require-internal-snapshot.yml"
  - "services/agent_harness_service/src/computers/agent_wake.rs"
  - "services/agent_harness_service/src/computers/agent_wake/test.rs"
severity: user-facing
source: written
---

# fix(auth): refuse outside callers on internal routes declared one at a time

[#678](https://github.com/macro-inc/macro-internal/pull/678).

## Symptom

Internal routes declared one at a time, or nested at a longer `/internal/..`
prefix, answered callers without the internal key from their body limits,
middleware, path parsing and method routing: a malformed id got 400 and a
wrong method 405, where a guarded route answers 401.

## Root cause

[#676](https://github.com/macro-inc/macro-internal/pull/676) put
`require_internal` over each `.nest("/internal", ..)` tree, and its ast-grep
rule checked only that call. Agent session purge, tool actions and account
deletion, coding-agent commands, session notifications, agent git repos and
brain migrations, release channels, runtime updates, the connector catalog's
write path, integrations' account removal and agent wake were mounted with
`.route("/internal/..")` or at `/internal/<name>`, so only each handler's
`InternalOnly` extractor guarded them, after everything else had run.

## Fix

A router that owns its prefix ends in `.layer(require_internal(..))` and is
nested. A route whose prefix other routers share puts the layer on its method
router, which also guards its 405. Every handler already took `InternalOnly`,
so no caller changes. The teammates admin route is left as is: it takes the
operator key, which no service holds, and refuses the internal key.

## How it was found

Code reading after #676, searching for `/internal` routes outside a nested
tree.

## Prevention

`rust-internal-routes-require-internal` checks every `.nest` and `.route` at
`/internal` or under it, and refuses `nest_service`, `route_service` and the
path in a constant there; it flagged 30 mounts in eleven files before this
change. Each router's tests refuse outside callers before routing, and one
shows a nested tree merged into a service keeps the service's 404. CS-76
covers lone routes.

## Prior art

- [#676](https://github.com/macro-inc/macro-internal/pull/676) guarded the
  `/internal` trees this change extends.
- [#7899](https://github.com/macro-inc/macro/pull/7899) put an id lookup ahead
  of authentication on internal document routes.

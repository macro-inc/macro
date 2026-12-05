---
name: pattern-hex
description: The ports-and-adapters (hexagonal) layout every Rust backend crate follows — domain, inbound, outbound, composition root. Load before adding or changing code in crates/ or services/, especially handlers, AI tools, listeners, domain services and ports, repositories, or external clients, and when reviewing a Rust diff for layering.
---

# Hexagonal pattern

Domain models, ports, and services are the centre; inbound and outbound
adapters are replaceable shells; a composition root wires concrete adapters in.

```text
inbound adapters ──► domain ports/models/services ◄── outbound adapters
composition root ──► inbound + domain service + outbound implementations
```

## Role model

`crates/user_api_key`: the smallest crate with every layer (models, ports, a
service with policy, an axum router, a Postgres repo). `crates/channel_labels` and `crates/github_pull_requests` (adds a broker
adapter and S3 store) are the same shape at larger sizes.

Don't copy: `crates/macro_db_client` (a shared grab bag of queries, CS-23) or
handlers under `services/<svc>/src/api/` (pre-hexagonal; extend in place).

## Layout

| Layer | Path | Holds |
| --- | --- | --- |
| Domain | `src/domain.rs` + `src/domain/{models,ports,service}.rs` | models, commands, typed errors, the service trait and its implementation, port traits for everything it needs (repositories, publishers, clients, clocks), all business policy |
| Inbound | `src/inbound/axum_router.rs`, `src/inbound/toolset.rs`, `src/inbound/<worker>.rs` | axum handlers, AI tools, queue/Kafka consumers: parse, authenticate, call one service method, map the result |
| Outbound | `src/outbound/pg_<thing>_repo.rs`, `src/outbound/<client>.rs` | SQLx, S3, Redis, HTTP, Kafka/SQS adapters implementing ports |
| Composition root | `services/<svc>/src/main.rs` / `server.rs` (DSS: `services/document_storage_service/src/api/context.rs`) | builds adapters, injects them into services, mounts routers |

Adapters sit behind Cargo features (`inbound`, `outbound`, `postgres`, …) so a
consumer of the models does not compile axum or SQLx.

## Rules

The enforceable rules are in
[`rust/architecture.md`](../../rules/rust/architecture.md) (CS-23, 25, 27, 30,
31, 51–53, most backed by ast-grep) and
[`rust/guardrails.md`](../../rules/rust/guardrails.md) (only a composition root
constructs another crate's outbound adapters). In short:

- `domain/` imports no axum, HTTP, SQLx, AWS, Redis, reqwest, Kafka,
  environment variables, or `crate::inbound`/`crate::outbound`.
- `inbound/` makes no business decisions, runs no SQL (CS-53), starts no
  transactions, and calls no outbound implementation directly.
- `outbound/` imports nothing from `inbound/` and invents no policy; it returns
  facts for the domain to decide on.
- Authorization policy lives in the domain service and arrives as a typed
  receipt: [pattern-permissions](../pattern-permissions/SKILL.md).
- Async ports are native `impl Future + Send`; `#[async_trait]` only for an
  object-safe `Arc<dyn Port>` (CS-60). Errors per CS-56.

## Before writing

For each file you touch, answer: which layer is it; what use case changes;
which domain command, model, and error represent it; which service method the
adapter calls; which ports the service needs; where authorization is decided and
which domain test covers allow and deny. A missing answer is a boundary to design
first.

## Inspect a crate

```bash
CRATE=crates/documents
# Domain must not know transport or infrastructure.
rg -n "use (axum|http::StatusCode)|IntoResponse|Json<|Router|HeaderMap|sqlx::|PgPool|aws_sdk|redis::|reqwest|crate::inbound|crate::outbound" "$CRATE/src/domain" --glob '*.rs'
# Inbound should not persist or call infrastructure.
rg -n "sqlx::|query!|query_as!|PgPool|Transaction|aws_sdk|redis::|opensearch|reqwest" "$CRATE/src/inbound" --glob '*.rs'
# Outbound must not depend on inbound transport.
rg -n "crate::inbound|axum|IntoResponse|Json<|Router|StatusCode" "$CRATE/src/outbound" --glob '*.rs'
```

Every hit needs a reason that fits the layer table. `just check` runs the
ast-grep rules over changed files.

## Existing violations

Don't add to an adapter that already breaks the rules. When the task touches
that use case, move the policy into the domain as part of the change; if that
refactor is large, ask before doing it and offer the smallest compliant step.

## Test

Domain services are tested with hand-written fakes of their ports, covering
allow, deny, and business-rule cases; outbound repos with `#[sqlx::test]`;
handlers only for transport mapping. See [pattern-testing](../pattern-testing/SKILL.md).
When you finish, say that the boundary was checked and where policy lives.

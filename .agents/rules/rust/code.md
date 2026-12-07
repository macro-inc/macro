---
description: "Type design, idioms, errors and observability, performance, and tests."
paths:
  - "crates/**/*.rs"
  - "services/**/*.rs"
  - "tooling/**/*.rs"
globs: "crates/**/*.rs,services/**/*.rs,tooling/**/*.rs"
alwaysApply: false
---

# Rust code

- **CS-10** Wrap raw `String` ids, tokens, and model ids in a newtype that
  validates shape at construction. Reuse the existing type for that id (its id
  crate, or the provider SDK's, e.g. `stripe::PriceId`); never define a second.
- **CS-11** A closed set of string values is an enum, not a `String`.
- **CS-12** Absence is `Option<T>`, never a sentinel value or convention.
- **CS-13** Tri-state data (not loaded / missing / present) is one flat enum.
- **CS-19** Third-party errors get their own variant. A provider outage (5xx,
  429, unreachable, undecodable) is an `upstream_error::UpstreamError`, answered
  502/503; a 429 the caller must pace on stays a typed rate limit, retried after
  `Retry-After`, then answered 429 with `Retry-After`.
- **CS-20** A rate-limited provider needs a fallback (model, retry, or
  documented degradation).
- **CS-21** Meter usage on every invocation path, MCP-triggered calls included.
- **CS-22** `#[tracing::instrument]` takes `err` on `Result` functions only, and
  not when the error or its causes can quote user content: then log
  `tracing::error!` with a fixed error-kind field. Never `level = "info"`. Log
  errors as fields (`error = ?e`), with `.inspect_err` over `if let Err(e)`.
- **CS-40** Repeated literals become named consts.
- **CS-41** Use `#[expect(..., reason = "...")]` on the narrowest item, never
  `#[allow(...)]`, which rots silently when the lint stops firing.
- **CS-42** Don't restate trait bounds a supertrait implies.
- **CS-43** Use the smallest type that rules out invalid states (unsigned
  counters, `u8` for values that can't pass 255).
- **CS-44** Large inline strings go in files, loaded with `include_str!`.
- **CS-45** CLI binaries parse arguments with `clap`.
- **CS-47** Keep latency-critical services thin: push bytes directly, not
  through presigned URLs or extra services; run background work in `wait_until`.
- **CS-48** No per-message work on hot websocket paths: batch, flush on a timer.
- **CS-49** Tests live in a sibling `test.rs`, not inline `#[cfg(test)]` blocks
  ([Rust guide](../../../docs/development/rust.md#test-the-affected-packages)).
- **CS-54** New library crates set `#![deny(missing_docs)]` and document every
  public item; don't mark doc code blocks `ignore` unless directed.
- **CS-55** AI spans follow the GenAI conventions (`crates/platform/telemetry/genai_telemetry`).
  The session actor projects every harness's ACP frames onto `invoke_agent` /
  `execute_tool`, so harness runtimes add none (`agent_inmem` disables its own);
  outside sessions the agent loop and `ToolSet::try_tool_call` own them, so
  tools and toolsets open none. Prompts, tool arguments, and results never go in
  span fields or logs. Read `ContentPolicy::current()` at record time; spawned
  work keeps a `withhold_content` scope via `withhold_content_if`, and errors in
  it name only their kind (model or serde text can quote content).
- **CS-68** No `#[non_exhaustive]` except on types published outside the
  workspace: exhaustive matches carry a new variant to every handler.
- **CS-69** Derive serde, schema, and other traits on the type itself; add a
  wire type only when the shape really differs.
- **CS-73** A function reaching a service's router or composition root is never
  a non-generic `pub async fn`, even privately: rustc compiles its body in every
  build. Use `pub(crate) async fn`, or `pub fn run() -> impl Future` over a
  private `async fn` when another crate calls it.

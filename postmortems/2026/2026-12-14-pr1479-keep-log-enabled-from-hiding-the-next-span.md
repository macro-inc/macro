---
pr: 1479
title: "fix(observability): keep log_enabled! from hiding the next span"
date: 2026-12-14
area: "observability"
crates:
  - "macro_entrypoint"
  - "workspace_hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/platform/macro_entrypoint/AGENTS.md"
  - "crates/platform/macro_entrypoint/Cargo.toml"
  - "crates/platform/macro_entrypoint/src/lib.rs"
  - "crates/platform/macro_entrypoint/src/test.rs"
  - "crates/workspace_hack/Cargo.toml"
  - "postmortems/2026/2026-12-14-pr1479-keep-log-enabled-from-hiding-the-next-span.md"
severity: internal
source: written
---

# fix(observability): keep log_enabled! from hiding the next span

[#1479](https://github.com/macro-inc/macro-internal/pull/1479).

## Symptom

On a local stack, some gRPC calls to the document storage service had no
`rpc.server` span in Tempo, and the service's own span under it started a new
trace instead of joining the caller's. Which calls lost it changed from run to
run.

## Root cause

Every service bridged `log` records into `tracing` with the bare `LogTracer`
that `SubscriberInitExt::init` installs. Its `enabled` asks the subscriber, and
`tracing-subscriber` 0.3's per-sink filters keep their answers for the event
that should follow; with per-sink filters the registry answers true even when
none takes the record, so the answers stay behind. sqlx calls
`log::log_enabled!` before every query and then logs nothing when no sink
takes the query. The next span on that thread whose callsite every sink
always takes (no filter question asked) read the stale answers and reached no
sink: not OTel, not the log output.

It happened at `RUST_LOG=info` too: every sink's filter is
`dependency_filter.and(..)`, and `DependencyLogFilter` gives no level hint, so
`log`'s max level was `TRACE` and sqlx's debug-level question reached the
logger for every query.

## Fix

`macro_entrypoint` installs `LogBridge`, which sends records through
`LogTracer` but answers `enabled` from the level alone, never asking the
subscriber. Under the level ceiling the subscriber already answered true, so
what dependencies see is unchanged; a record that is logged still asks the
subscriber and then sends an event, which clears the answers.

## How it was found

Tracing gRPC calls across services: a diagnostic build showed the
`rpc.server` span present in the registry with no OTel context, and a test
reproduced it with `log::log_enabled!` alone, called as sqlx calls it.

## Prevention

`asking_whether_log_is_on_hides_nothing_after_it` asks the bridge as sqlx
does and forwards records a sink takes and none takes, then checks the span
after each reaches both sinks; it failed with `LogTracer`'s answer. The
crate's guide says to keep the bridge. `tracing::enabled!` with no event after
it can still leave the answers behind where sinks' filters disagree.

## Prior art

- [#20](https://github.com/macro-inc/macro-internal/pull/20): an
  `event_enabled` veto left the same per-sink filter state behind and lost the
  next event; it was fixed by filtering by callsite (`DroppedCallsite`).
- [#1444](https://github.com/macro-inc/macro-internal/pull/1444)
  `postmortems/2026/2026-12-14-pr1444-run-gemini-4-neon-and-carbon-again-and-list-them-as-release-channels.md`:
  code reads `enabled!` answers to decide what to run, so an answer must not
  turn true where no sink takes the callsite.
- Pattern: `tracing-subscriber` 0.3's per-sink filter state survives any
  question not followed by the event it was asked about.

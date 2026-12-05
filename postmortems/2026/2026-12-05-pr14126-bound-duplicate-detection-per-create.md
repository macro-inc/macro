---
pr: 14126
title: "fix(task-dedup): bound duplicate detection per create"
date: 2026-12-05
area: "task-dedup"
crates:
  - "task_dedup"
  - "documents"
  - "document_storage_service"
paths:
  - ".sqlx/query-10bf501670966259cfcb441f519bf04a5ff4827980d61db77cf7645ed9bf551b.json"
  - ".sqlx/query-170411ea24963c7605046d59dbf2bc32d23c2d62e36a11e3875a8b84e8f1e062.json"
  - ".sqlx/query-7652c46537a2279a096957c36c7986f01bf9ea38b82dce7688a48010c3c07a79.json"
  - ".sqlx/query-dce8c5095d5fac452a10d2c778e3ccee11bc7dcecb041d738c440d5dedab7e94.json"
  - "Cargo.lock"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/inbound/axum_router.rs"
  - "crates/documents/src/inbound/axum_router/create_task.rs"
  - "crates/documents/src/inbound/axum_router/task_duplicates.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/task_dedup/AGENTS.md"
  - "crates/task_dedup/Cargo.toml"
  - "crates/task_dedup/src/domain/budget.rs"
  - "crates/task_dedup/src/domain/budget/test.rs"
  - "crates/task_dedup/src/domain/cache.rs"
  - "crates/task_dedup/src/domain/cache/test.rs"
  - "crates/task_dedup/src/domain/content.rs"
  - "crates/task_dedup/src/domain/content/test.rs"
  - "crates/task_dedup/src/domain/mod.rs"
  - "crates/task_dedup/src/domain/models.rs"
  - "crates/task_dedup/src/domain/ports.rs"
  - "crates/task_dedup/src/domain/runner.rs"
  - "crates/task_dedup/src/domain/runner/test.rs"
  - "crates/task_dedup/src/domain/service.rs"
  - "crates/task_dedup/src/domain/service/test.rs"
  - "crates/task_dedup/src/domain/telemetry.rs"
  - "crates/task_dedup/src/lib.rs"
  - "crates/task_dedup/src/outbound/judge.rs"
  - "crates/task_dedup/src/outbound/lexical.rs"
  - "crates/task_dedup/src/outbound/mod.rs"
  - "crates/task_dedup/src/outbound/postgres.rs"
  - "crates/task_dedup/src/outbound/postgres/test.rs"
  - "crates/task_dedup/tests/eval/cases/empty_task_embedding.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(task-dedup): bound duplicate detection per create

[#14126](https://github.com/macro-inc/macro/pull/14126), merged 2026-12-05.

## Symptom

An agent created about 1000 identically titled tasks in a few minutes on dev.
document-storage-service sat at 100% CPU with p95 latency of 15-24 s for every
endpoint, and match rows kept being written minutes after the creates stopped.

## Root cause

`create_task` started an unbounded `tokio::spawn` per create for duplicate
detection, with no concurrency limit, rate limit or timeout. Each job judged up
to 10 candidates and, for every duplicate, walked the whole active duplicate
component with an uncapped recursive CTE and upserted every pair one round trip
at a time. With identical titles every candidate was a duplicate, concurrent
jobs raced the per-task trim, components grew to hundreds of tasks, and each
create cost roughly the square of the component times ten.

## Fix

Creates enqueue on `TaskDedupRunner`: four workers, a queue bounded overall
and per owner and served round robin, one job per document, and a 120 s timeout
covering the body render and the pipeline, with explicit drop outcomes. The
pipeline skips the judge for identical normalized content, judges each distinct
content once, caches embeddings and verdicts, and budgets judge calls per owner
and globally. The component is read once per job with a SQL LIMIT, closed only
within the cap, and written in one batched upsert.

## How it was found

The dev incident: service metrics, then read-only counts in the dev database
(a 648-task component, tasks with up to 363 active matches), then reading the
detection path.

## Prevention

`src/domain/runner/test.rs` runs 2000-create bursts through the runner and the
real service and asserts one embedding call, no judge calls, linear match writes
and per-owner fairness; the Postgres test asserts a 600-task component gets at
most `duplicate_limit` writes. `crates/task_dedup/AGENTS.md` records the
invariants.

## Prior art

- #11555: per-caller lanes so one caller's burst can't delay everyone else.
- #8912: cap work across callers, not only per caller; per-process limits don't
  cap across replicas.
- #7914, #10942: replace unbounded per-item work with bounded batches.
- #4095: dedupe identical in-flight work with an in-flight set, not
  check-then-spawn.
- #10237: admission control in front of the expensive work.

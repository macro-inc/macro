# task_dedup

Duplicate task detection: embed a task, search a pgvector corpus, rerank and
judge candidates with an LLM (`src/domain/service.rs`, generic over its ports;
the production `TaskDedup` alias is in `src/lib.rs`).

## Invariants

- New tasks go through `TaskDedupRunner::enqueue` (`src/domain/runner.rs`),
  never a bare spawn: a fixed worker pool, a queue bounded overall and per
  owner and served round robin, one job per document at a time, and a timeout
  covering the body render and the pipeline. Over-limit jobs are dropped with a
  `JobOutcome` on the `task_dedup.detect` span and the `task_dedup.jobs` metric.
  A dropped job leaves its task without an embedding, so similarity search
  can't find it until `backfill_task_embeddings` (`src/bin/`) fills the gap;
  size the queue caps from production create rates so real bursts aren't
  dropped (see `TaskDedupRunnerConfig::default`). Owners with fewer than
  `owner_reserve` jobs waiting are admitted past the global cap, so bursting
  owners can't drop a person's single create.
- Tuning is pinned in `TaskDedupConfig` / `TaskDedupRunnerConfig` defaults; no
  env vars or Doppler keys.
- Keep model calls short-circuited: an identical (case/whitespace-folded) title
  and body is a duplicate without the judge, each distinct candidate content is
  judged once per job, embeddings and verdicts are cached by normalized content,
  and judge calls draw on per-owner and global budgets (part of the global
  budget is reserved for an owner's first `max_judge_candidates` calls in the
  window). A spent budget still stores the embedding (similarity search
  depends on it), but the candidates it couldn't judge are skipped for good,
  not retried. Fallback verdicts (`JudgeResult::fallback`, including judge
  timeouts) are never cached.
- Every provider call has its own timeout inside the job timeout: a judge call
  past `judge_timeout` is a fallback not-duplicate, a slow rerank falls back to
  vector order, and a slow embedding fails the run. One stalled provider must
  not hold a worker for the whole job timeout.
- Matches close over a duplicate component read once per job and capped at
  `component_cap()` in SQL; over the cap only the direct pairs are written. All
  pairs go in one sorted `upsert_matches` statement. Never write per pair or
  walk an uncapped component: that is what turned a burst of identical creates
  quadratic.

## Checks

- `cargo test -p task_dedup` (`SQLX_OFFLINE` unset). The runner tests include
  burst harnesses (`src/domain/runner/test.rs`) that print what a burst cost;
  run them with `--nocapture` when changing the pipeline's call pattern.
- `just crates/task_dedup/eval [name]` runs the labeled corpus
  (`tests/eval/cases/`, auto-discovered) with real provider calls: it needs
  local MacroDB plus `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` and
  `CEREBRAS_API_KEY`, costs money and is noisy. Read the `justfile` first.

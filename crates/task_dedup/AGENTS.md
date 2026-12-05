# task_dedup

Duplicate task detection: embed a task, search a pgvector corpus, rerank and
judge candidates with an LLM (`src/domain/service.rs`, generic over its ports;
the production `TaskDedup` alias is in `src/lib.rs`).

## Gotchas

- Treat Duplicate as canceled: omit Duplicate from active duplicate suggestions without counting Duplicate as completed.

## Checks

- `cargo test -p task_dedup` (`SQLX_OFFLINE` unset).
- `just crates/task_dedup/eval [name]` runs the labeled corpus
  (`tests/eval/cases/`, auto-discovered) with real provider calls: it needs
  local MacroDB plus `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` and
  `CEREBRAS_API_KEY`, costs money and is noisy. Read the `justfile` first.

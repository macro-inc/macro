# task_dedup

Duplicate task detection: embed a task, search a pgvector corpus, rerank and
judge candidates with an LLM (`core/src/service.rs`, generic over its ports;
the production `TaskDedup` alias is in `src/lib.rs`). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- Treat Duplicate as canceled: omit it from active suggestions without counting it as completed.
## Checks

- `cargo test -p task_dedup_core -p task_dedup_outbound -p task_dedup_cli` (`SQLX_OFFLINE` unset).
- `just crates/projects/tasks/task_dedup/eval [name]` runs the labeled corpus
  (`tests/eval/cases/`, auto-discovered) with real provider calls: it needs
  local MacroDB plus `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` and
  `CEREBRAS_API_KEY`, costs money and is noisy. Read the `justfile` first.

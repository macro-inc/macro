# task_dedup

## What it is

Part of the Projects/Tasks feature — detects duplicate tasks by embedding a
task, searching a pgvector corpus, and judging candidate duplicates with an
LLM.

## Start here

- `core/src/service.rs` exports the `TaskDuplicateDetection` interface used
  by the document router. The document storage service supplies OpenAI
  embeddings, Postgres/pgvector and the Cohere reranker.
- `core/src/service.rs`: the duplicate-detection workflow, generic over the
  embedding, vector-db, and judge ports.
- `outbound/src/{cohere,connection_gateway,judge,postgres}.rs`: concrete
  adapters for each port.
- `core/src/eval/corpus.rs`: labeled-corpus loading for the semantic eval.

## Scope

- Owns: the embed → search → rerank → judge pipeline and its Postgres/pgvector
  storage.
- Not here: the embedding provider implementation itself → `embedding` crate;
  task domain logic → `crates/documents/documents`/wherever tasks are modeled.

## Boundaries

- Depends on: `agent`, `embedding`, `lexical_client`; `backfill`-feature-gated
  `macro_entrypoint`, `macro_aws_config`, `secretsmanager_client`.
- Used by: `services/document_storage_service`, `crates/documents/documents`.

## Recipes

- Add a judge or embedding provider: implement the matching port in
  `core/src/ports.rs` → new `outbound/src/<provider>.rs` → wire into the
  document storage service.
- Add an eval case: drop a file under `tests/eval/cases/` (auto-discovered by
  `cli/tests/eval/main.rs`) → `just crates/projects/task_dedup/eval [name]`.

## Checks

- `cargo test -p task_dedup_core -p task_dedup_outbound -p task_dedup_cli` (`SQLX_OFFLINE` unset).
- `just crates/projects/task_dedup/eval` — real OpenAI/Anthropic/Cohere calls against
  the labeled corpus; needs local MacroDB plus `OPENAI_API_KEY`,
  `ANTHROPIC_API_KEY`, `CEREBRAS_API_KEY`. Costs money and is noisy; read
  before running (see `justfile`).

## Related

- Rules: `.agents/rules/rust/architecture.md`

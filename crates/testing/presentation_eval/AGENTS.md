# presentation_eval

## What it is

An opt-in evaluation of AI presentation edits: cases run an instruction
against a corpus deck in Code Mode (the production code-mode tools, programs
calling the SDK against an in-process stub of the presentation routes), then
check the edited deck. See `README.md` for running it and its cost.

## Scope

- Owns: cases (`cases/`), deterministic checks over `pptx_engine` outlines,
  golden no-model replays, the model runner and its reports.
- Not here: the presentation service and routes → `crates/documents/documents`; the SDK
  facade → `packages/sdk/src/entities/presentations/`; rendering fidelity →
  `pptx_corpus` in `crates/engines/pptx`.
- `src/stub.rs` mirrors the document router's presentation routes with its
  request and response types; keep it in step when a route changes.

## Gotchas

- Never edit a case's expectations to make a model pass; fix the case only
  when the expectation is wrong for the instruction.
- Committed cases use corpus decks only; third-party decks are `local/` cases
  read from `PRESENTATION_EVAL_LOCAL_DECKS` and never committed.
- Model runs cost money and stay local; the golden replay
  (`cargo test -p presentation_eval -- --include-ignored goldens`) needs no
  key, only Deno 2.9.6.
- Label `judge/labels.json` items from their renders before running the judge
  on them, and never relabel an item to match the judge.
- Never change a prompt, SDK doc, tool description or schema while looking at held-out
  (`cases/heldout/`) failures, and never record goldens for them.

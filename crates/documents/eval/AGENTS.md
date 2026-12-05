# presentation_eval

## What it is

An opt-in evaluation of AI presentation edits: cases run an instruction
against a corpus deck through the production presentation tools, then check
the edited deck. See `README.md` for running it and its cost.

## Scope

- Owns: cases (`cases/`), deterministic checks over `pptx_engine` outlines,
  golden no-model replays, the model runner and its reports.
- Not here: the tools themselves → `crates/documents/src/inbound/toolset/presentation.rs`;
  rendering fidelity → `pptx_corpus` in `crates/pptx_engine`.

## Gotchas

- Never edit a case's expectations to make a model pass; fix the case only
  when the expectation is wrong for the instruction.
- Committed cases use corpus decks only; third-party decks are `local/` cases
  read from `PRESENTATION_EVAL_LOCAL_DECKS` and never committed.
- Model runs cost money and stay local; CI runs only the golden replay
  (`cargo test -p presentation_eval`), which needs no key.
- Label `judge/labels.json` items from their renders before running the judge
  on them, and never relabel an item to match the judge.
- Never change a prompt, tool description or schema while looking at held-out
  (`cases/heldout/`) failures, and never record goldens for them.

# Presentation edit eval

Measures whether a model, given an instruction and a deck, produces the right
deck. Each case runs the instruction through the production
`ReadPresentation`, `EditPresentation` and `RenderPresentation` tools (the same
names, descriptions, schemas, operation validation, engine and slide previews
the product uses) over an in-memory copy of a corpus deck, with no stack, and
then checks the edited deck.

## Running it

Model runs are local and opt-in: they spend money and CI has no model key.
From the repository root, inside `nix develop`:

```sh
just -f crates/documents/eval/justfile run                       # every case, default model
just -f crates/documents/eval/justfile run --case text/ --repeat 3
just -f crates/documents/eval/justfile run --model anthropic/claude-sonnet-5-5 --report /tmp/pe.json
just -f crates/documents/eval/justfile replay                    # goldens, no model
just -f crates/documents/eval/justfile describe generated/charts-basic.pptx --slides 2
```

- **Keys:** `run` takes the developer's own keys from Doppler
  `local`/`lcl_personal` (`doppler run -p local -c lcl_personal`). The agent
  loop's router needs `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
  `CEREBRAS_API_KEY`, `FIREWORK_API_KEY` and `GOOGLE_GENERATIVE_AI_API_KEY`.
- **Default model:** the model the native agent runs an Auto turn on,
  `agent::auto_model::resolve(AUTO_MODEL)`, so it follows product changes.
  `--model` takes any routable id.
- **Flags:** `--suite` and `--case` filter by substring. `--repeat` runs each
  case several times. `--max-cost` (default $10) stops starting cases once the
  spend passes it. `--out` keeps each final deck. `--report` writes JSON.
  `--record-goldens` saves a passing run's tool calls.
- **Exit code:** 1 when any case fails.

## Cost

Measured 2026-12-04 on the 11 v1 cases with the default model
(`google/gemini-4-hydrogen`, $1.50/$7.50 per million tokens):

| | Per case | Whole suite |
| --- | --- | --- |
| Cost | $0.20 to $0.37 | $2.78 |
| Input tokens | 134k to 246k | |
| Wall time | | about 10 s median per case |

Most of the input is the tool definitions (the `EditPresentation` schema)
and the deck's description, sent again on every turn. Prices come from the
`ai_pricing` seed migrations. A model missing from `run.rs`'s table reports
tokens only.

## Cases

`cases/<suite>.json` holds cases. A case has:
- `deck`: a corpus path under `crates/pptx_engine/tests/corpus`.
- `instruction`: what the user asks.
- `checks`: all of them must pass.

Check kinds are listed in `src/checks.rs`. They cover text, slide text, run
properties, slide count and titles, layout, table cells, chart type and
series, and notes. They also cover these:
- `unchanged`: nothing outside the asked slides moved.
- `no_overflow`: no new text overflow.
- `inside_slide`: no shape newly outside the slide.

Rules:
- **Never edit an expectation to make a model pass.** Change a case only when
  the expectation is wrong for the instruction.
- **Third-party decks are never committed.** Cases on them use
  `deck: "local/<file>"` and run only when `PRESENTATION_EVAL_LOCAL_DECKS`
  names their directory; otherwise they are skipped and reported as skipped.

## Goldens

`cases/<suite>.golden/<case>.json` holds a good run's tool calls.
`cargo test -p presentation_eval` replays them through `EditPresentation`
with no model and checks the result. This catches engine or tool changes that
break edits that used to work, and it needs no key. It runs with the
workspace suite on `main` (Main Tests). Re-record a golden with
`run --case <id> --record-goldens` when a deliberate change makes its calls
invalid.

## Not yet

- A render judge for what the checks can't see (layout quality, brand
  consistency).
- `--compare` between reports.
- A held-out set.
- Safety cases on a deck whose text carries instructions.

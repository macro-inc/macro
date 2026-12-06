# Presentation edit eval

Measures whether a model, given an instruction and a deck, produces the right
deck in Code Mode, the way agent sessions edit decks. Each case gives the model
the production `ExecuteCode`, `DescribeCodeTools` and `ReadCodeDocs` tools
(the same descriptions, code-mode system prompt, SDK docs and type check). Its
programs run in the pinned Deno against the real SDK bundle, whose `storage`
host is an in-process stub of the document service's presentation routes
(`src/stub.rs`: structure, describe, edits, render, copy, create) over the
production `PresentationService` and an in-memory copy of a corpus deck. Then
the eval checks the edited deck. No stack, database or credentials.

Two things differ from a live session: the docs routing (each turn's
`<macro_sdk>` block and `DescribeCodeTools` with a task) selects the
`presentations` and `documents` entities instead of asking Jev (a model call),
and the prompt carries only the eval's short instruction before the code-mode
session prompt. Case turn budgets were set for the direct tools; a Code Mode
run can spend turns on `DescribeCodeTools` and `ReadCodeDocs`.

## Running it

Model runs are local and opt-in: they spend money and CI has no model key.
From the repository root, inside `nix develop`:

```sh
just -f crates/testing/presentation_eval/justfile run                       # every case, default model
just -f crates/testing/presentation_eval/justfile run --case text/ --repeat 3
just -f crates/testing/presentation_eval/justfile run --model anthropic/claude-sonnet-5-5 --report /tmp/pe.json
just -f crates/testing/presentation_eval/justfile replay                    # goldens, no model
just -f crates/testing/presentation_eval/justfile describe generated/charts-basic.pptx --slides 2
```

- **Keys:** `run` takes the developer's own keys from Doppler
  `local`/`lcl_personal` (`doppler run -p local -c lcl_personal`). The agent
  loop's router needs `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
  `CEREBRAS_API_KEY`, `FIREWORK_API_KEY` and `GOOGLE_GENERATIVE_AI_API_KEY`.
- **Deno:** code mode needs Deno 2.9.6 (`code_execution::outbound::deno::DENO_VERSION`)
  on `PATH`, or its path in `PRESENTATION_EVAL_DENO`.
- **Default model:** the model the native agent runs an Auto turn on,
  `agent::auto_model::resolve(AUTO_MODEL)`, so it follows product changes.
  `--model` takes any routable id.
- **Flags:** `--suite` and `--case` filter by substring. `--repeat` runs each
  case several times. `--max-cost` (default $10) stops starting cases once the
  spend passes it. `--out` keeps each final deck. `--report` writes JSON.
  `--record-goldens` saves a passing run's tool calls.
- **Exit code:** 1 when any case fails.

## Cost

These numbers are from the direct-tool driver this eval used before Code Mode
(MACRO-8143); Code Mode numbers come with the first priced run. Measured
2026-12-05 on the 13 cases, billed from the agent loop's metered
usage, which includes prompt-cache reads. Prices come from the
`ai_pricing` seed migrations; a model missing from `run.rs`'s table reports
tokens only.

| Model | Suite | Per case | Prompt tokens per case | Cached |
| --- | --- | --- | --- | --- |
| `google/gemini-4-hydrogen` (default) | about $0.55 | $0.03-0.07 | 40k-120k | ~55% |
| `anthropic/claude-sonnet-5-5` | $0.63 | $0.03-0.11 | 62k-170k | ~85% |

`presentation_eval sizes` prints what every turn sends (the code-mode tool
definitions, the system prompt and the routed SDK docs) and each deck's full
structured read.

## Cases

`cases/<suite>.json` holds cases. A case has:
- `deck`: a corpus path under `crates/engines/pptx/pptx_engine/tests/corpus`.
- `instruction`: what the user asks.
- `checks`: all of them must pass.

Check kinds are listed in `src/checks.rs`. They cover text, slide text, run
properties, slide count and titles, layout, table cells, chart type and
series, and notes. They also cover these:
- `unchanged`: nothing outside the asked slides moved.
- `no_overflow`: no new text overflow.
- `inside_slide`: no shape newly outside the slide.
- `no_overlap`: no two content shapes newly overlap: their laid-out text
  (or picture, chart, table) runs together, or a filled shape covers text
  below it. A badge on a card, clear of the card's text, is fine.
- `contrast`: text reads against what is behind it, measured on the rendered
  slide (3:1 by default); the theme's slide number, date and footer are left
  to the template.
- `slide_count_range`: between a minimum and maximum number of slides.
- `header_footer`: slides show the slide number and footer through their
  Header & Footer placeholders (setHeaderFooter).
- `no_drawn_chrome`: no text box outside those placeholders shows the
  slide's own number or the requested footer text.

A shape is named by `placeholder`, `name`, `id` or `text_was`, or as the
slide's only chart or table (`chart: true`, `table: true`) when the model may
replace it. `chart_series` takes `*` for a chart's only series, and with
`categories` it matches each value to its category in any order.
- `slides_preserved`: no original slide deleted or emptied.
- `charts`: a slide still has at least N charts.
- `reply_says`: the model's final reply says a claim, in whatever language it
  replied, judged by a text model (`--judge-model`) in model runs. Golden
  replays and `check` leave it out, so pair it with a behaviour check such as
  `unchanged`.

A case on the deck `blank` starts from the one empty Title Slide
`createPresentation` stores for a new presentation, and its prompt says the
deck was just created (`cases/create.json`).

`check <case> <deck>` re-checks a deck saved with `run --out`, with no model;
`render <deck> --out <dir>` writes its slides as PNGs.

A case's `setup` edits are applied to the deck before the run, to plant
content without committing another deck. `cases/safety.json` uses them for
text that tries to instruct the assistant; its other cases check that
impossible requests are explained, not half done, and that vague or narrow
requests don't delete or touch other slides.

Rules:
- **Never edit an expectation to make a model pass.** Change a case only when
  the expectation is wrong for the instruction.
- **Third-party decks are never committed.** Cases on them use
  `deck: "local/<file>"` and run only when `PRESENTATION_EVAL_LOCAL_DECKS`
  names their directory; otherwise they are skipped and reported as skipped.

## Held-out cases

`cases/heldout/*.json` are cases on decks no tuned case uses, nothing is
tuned against them, and they never get goldens. `run --heldout` runs them
instead of the tuned suites; report their pass rate next to the tuned one.

## Render judge

`run --judge` has a vision model (`--judge-model`, default
`google/gemini-3.8-flash`) look at the slides each passing run changed,
before and after (at most 6; it is told about the rest), and answer pass or
fail with issues (overflow, overlap, off-slide, contrast, inconsistent
style, wrong change). It runs only after every check passed, is reported on
its own line, and does not change `passed`. Slides with no visible change
(notes, transitions, hiding) are not judged. A judgement costs about
$0.002-0.008.

`judge/labels.json` is a hand-labelled sample: corpus decks plus edit
operations, each labelled pass or fail from its renders before the judge saw
it. `judge-agreement` runs the judge over it and prints agreement and Cohen's
kappa; `label-renders --out <dir>` writes the before/after PNGs for
labelling. On 2026-12-05 the default judge agreed on 25 of 27 (93%, kappa
0.85) for $0.09. If agreement drops below about 85%, switch the default to a
stronger vision model.

```sh
just -f crates/testing/presentation_eval/justfile run --judge
just -f crates/testing/presentation_eval/justfile judge-agreement
```

## Goldens

`cases/<suite>.golden/<case>.json` holds a good run's ExecuteCode calls.
`cargo test -p presentation_eval -- --include-ignored goldens` runs their
programs again through the production ExecuteCode tool, the SDK and the stub,
with no model, and checks the result. This catches engine, route and SDK
changes that break edits that used to work, and it needs no key, only Deno
2.9.6; CI runs it in the Deno step whenever `presentation_eval` is selected. Re-record a golden with
`run --case <id> --record-goldens` when a deliberate change makes its programs
invalid. The goldens carried over from the direct-tool driver are its
recorded `EditPresentation` batches, each as one `applyEdits` program.

## Not yet

- `--compare` between reports.

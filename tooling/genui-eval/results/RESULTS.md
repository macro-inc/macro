# Generative UI evaluation

`tooling/genui-eval` runs the model-facing interface for views, exactly as
the backend builds it at each commit (the agent session's system prompt and
ExecuteCode description, and legacy chat's `DisplayResults`), against real
models. Each case's history ends where an earlier step has read synthetic
workspace data; the model then writes a program that calls
`execution.views.present(view)` (session) or calls `DisplayResults` (chat),
and the view is decoded with `dynamic_ui::decode_offered_view`, with up to
three program rounds to fix problems. Claude Opus 5.5 scores each final view
1-5 on component choice, faithfulness to the case's facts, and clarity.

## Scenarios

16 cases, fictional data only. Expected widgets in brackets.

| case | ask | expected |
|---|---|---|
| spend-by-month | Chart my card spend by month since June. | chart |
| vendor-compare | Compare three payroll proposals and pick one (48 employees, multi-state). | comparison, table |
| week-summary | Summarize my week (calendar, email, tasks). | stats, events, timeline, steps, callout |
| launch-plan | Plan the Pulse mobile launch: who does what, what is done. | steps |
| pipeline-by-stage | What's in my sales pipeline by stage? (CRM table) | chart, stats, table |
| email-volume | Email per day over the last three weeks. | chart |
| top-customers | Top 10 customers by revenue this year. | table, chart |
| okr-progress | How is the team tracking on Q4 OKRs? | stats, table, steps |
| meeting-time | Find a 45-minute slot next week with three people. | choices |
| incident-timeline | What happened in yesterday's checkout outage? | timeline, callout |
| budget-vs-actual | Budget vs actual by department for Q3. | chart, table |
| hiring-funnel | Hiring funnel for one role. | chart, stats |
| control-factual | Who sent me the Q3 board deck? | no view |
| single-number | How much did we spend on one vendor in November? | stats or no view |
| ticket-categories | What are customers writing to support about? | chart, stats |
| mrr-trend | MRR against a $550k year-end goal. | chart, stats |

## Models

Claude Sonnet 5.5 (the paid default) and Opus 5.5 (Anthropic, adaptive
thinking), GPT-6 Astra (OpenAI Responses, high effort), Gemini 4 Hydrogen (the
free default). Each runs every case on both surfaces: 32 runs per model per
round. Round 0 offers today's widgets; rounds 1-4 offer generative UI.

## Headline metrics

Both surfaces together. "Presented" counts runs that showed a view; two cases
(control-factual, single-number) are right without one, so about 30 of 32 is
the ceiling. Round 0's expected-widget rate is against the new widgets, which
it did not have.

| round | model | presented | valid first try | expected widget | judge component / faithful / clarity | median prose words after view |
|---|---|---|---|---|---|---|
| 0 | sonnet-5.5 | 11/32 | 9/11 | 47% | 3.2 / 4.3 / 3.7 | 156 |
| 0 | opus-5.5 | 14/32 | 14/14 | 53% | 3.5 / 4.4 / 3.8 | 117 |
| 0 | gpt-6-astra | 25/32 | 25/25 | 72% | 3.6 / 3.9 / 3.7 | 12 |
| 0 | gemini-4-hydrogen | 23/32 | 21/23 | 75% | 3.6 / 4.4 / 3.4 | 16 |
| 1 | sonnet-5.5 | 20/32 | 9/20 | 75% | 3.9 / 4.6 / 4.2 | 91 |
| 1 | opus-5.5 | 23/32 | 22/23 | 84% | 4.3 / 4.5 / 4.0 | 95 |
| 1 | gpt-6-astra | 27/32 | 27/27 | 91% | 4.2 / 4.0 / 3.7 | 13 |
| 1 | gemini-4-hydrogen | 27/32 | 21/27 | 88% | 4.5 / 4.5 / 4.1 | 28 |
| 2 | sonnet-5.5 | 22/32 | 21/22 | 81% | 4.2 / 4.6 / 4.2 | 65 |
| 2 | opus-5.5 | 25/32 | 24/25 | 91% | 4.4 / 4.5 / 4.3 | 57 |
| 2 | gpt-6-astra | 30/32 | 30/30 | 100% | 4.4 / 4.0 / 3.8 | 20 |
| 2 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.7 / 4.3 / 4.3 | 26 |
| 3 | sonnet-5.5 | 27/32 | 27/27 | 97% | 4.6 / 4.6 / 4.2 | 76 |
| 3 | opus-5.5 | 28/32 | 28/28 | 100% | 4.8 / 4.4 / 4.4 | 53 |
| 3 | gpt-6-astra | 30/32 | 30/30 | 100% | 4.3 / 4.1 / 3.8 | 24 |
| 3 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.6 / 4.5 / 4.0 | 34 |
| 4 | sonnet-5.5 | 28/32 | 28/28 | 100% | 4.7 / 4.4 / 4.3 | 74 |
| 4 | opus-5.5 | 29/32 | 29/29 | 100% | 4.7 / 4.5 / 4.5 | 46 |
| 4 | gpt-6-astra | 30/32 | 30/30 | 97% | 4.4 / 4.2 / 3.9 | 22 |
| 4 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.6 / 4.6 / 4.2 | 36 |

## What changed each round, and why

- **Round 0, today's widgets.** Claude answered most data questions with
  markdown tables in prose; GPT and Gemini presented more but leaned on
  markdown widgets. Plans, comparisons, meeting picks and OKRs had no widget.
- **Round 1, generative UI added.** Expected widgets rose to 75-91%. Found:
  models passed `{ view }` instead of the view (Sonnet 0/11 valid first try),
  because the schema's root object had a `view` property; decode problems
  listed only the old widget types, so a model that guessed a type retried
  with old widgets; nobody used `choices` for the meeting time; programs typed
  numbers in instead of computing them; Claude's prose restated the view.
- **Round 2, schema and guidance fixes.** The schema's root became the view,
  a wrapped view is refused with how to pass it, problems list the offered
  widgets, and guidance named when to use choices, timeline and steps and to
  compute every number in the program. Wrapping disappeared (Sonnet 21/22
  valid first try), programs read their data (GPT 1/13 to 15/15), choices
  were used 7 of 8 times. Claude still skipped the view in some sessions.
- **Round 3, "present, don't write markdown".** Firmer guidance, a one-to-two
  sentence takeaway, only facts from the data. Claude presented in 14/16
  sessions (from 10-11), expected widgets 97-100%. Side effect: "only facts
  from the data" made models refuse to assume a currency (`XXX`, "currency
  not specified").
- **Round 4, currency and claims.** Money defaults to USD, stated claims are
  computed in the program, timeline titles summarize. Currency returned
  (unknown-currency views 6 to 1) and GPT faithfulness rose to 4.2.

Still open after round 4: no model chose a donut or area chart; Sonnet's
prose after a view stays long (about 75 words) and invented claims show up in
labels and badges; the week summary lists done and open tasks together; GPT
sometimes omits the chart and pads with caveats; Gemini invents a widget type
in one chat case every round.

## Final screenshots

Eight round-4 views that together show every new widget, each at desktop and
phone in light and dark:

| case | model | surface | shows |
|---|---|---|---|
| budget-vs-actual | opus-5.5 | session | stats, horizontal grouped bar chart, table |
| pipeline-by-stage | sonnet-5.5 | session | stats, bar chart with value labels, table |
| mrr-trend | gemini-4-hydrogen | session | stats with change and progress, line chart with goal |
| vendor-compare | gemini-4-hydrogen | session | comparison with recommended option |
| meeting-time | sonnet-5.5 | session | choices |
| launch-plan | sonnet-5.5 | session | steps with statuses, warning callout |
| ticket-categories | opus-5.5 | session | stats, horizontal bar chart with labels |
| incident-timeline | opus-5.5 | session | stats, timeline |

Run a round: `nix develop -c bun tooling/genui-eval/src/main.ts --round <n>`
(see `tooling/genui-eval/AGENTS.md`).

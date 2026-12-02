# dynamic_ui

## What it is

The view an agent shows a person (`execution.views.present` in agent
sessions, `DisplayResults` in chat), as the web's dynamic-UI renderer draws
it. `View` and `Widget` are the source of truth: decoding into them, with
`decode_view`'s check of what one field cannot say alone, is the only
validation; the model's JSON Schema comes from them through schemars, and the
web's TypeScript through specta.

## Start here

- `src/view.rs`: `View`, `Widget` and their parts. A variant's doc comment is
  the model's guidance for it; it reaches ExecuteCode's description and the
  `DisplayResults` tool schema.
- `src/query.rs`: the list widget's filter, the web's Next Soup `Query`.
- `src/chart.rs`: the chart widget's parts and its bounds (300 labels, five
  series: the saved-query chart's limits, since the web draws it the same way;
  a donut's one series of two to eight slices).
- `src/widgets.rs`: the parts and bounds of generative UI's widgets (table,
  stats, comparison, choices, callout, steps); `src/format.rs` the number
  format charts, tables and stats share.
- `src/offer.rs`: `Offer` and `GENERATIVE_UI_FLAG` (`enable-generative-ui`,
  the web flag's key too). `Offer::Views` tells a model what it read before
  generative UI, word for word: `present_view_schema(Offer::Views)` and
  `ViewWithoutGenerativeUi` prune generative UI's widgets, chart kinds and
  fields, and put the chart's old guidance back (`CLASSIC_CHART*`).
  `Offer::GenerativeUi`'s schema root is the view itself, so models do not
  wrap it in `{ view }`. Hosts pick the offer per person through
  `agent_code_mode::domain::GenerativeUiPolicy`.
- `src/present_view.md`: when to present a view and which widget to reach
  for, for a model offered generative UI; `PRESENT_VIEW_DESCRIPTION` in
  `lib.rs` is the text everyone else reads.
- `src/decode.rs`: `decode_view`, `decode_offered_view` and
  `deserialize_view`/`deserialize_generative_view`. A field the types do not
  name is ignored. After decoding, `widgets_problem` checks what crosses
  fields: a chart's labels, series and kind, a table's rows against its
  columns, counts the schema bounds, and formats. `Offer::Views` refuses
  generative UI's widgets (in containers too) and chart kinds with the
  problem serde gave before them (`CLASSIC_WIDGETS`), ignores the chart's
  newer fields, and keeps the old series-name problem; `Offer::GenerativeUi`
  checks everything, including summaries and choices' replies (one line,
  bounded, distinct: each is sent as the user's own words). Serde on `View`
  takes every widget, for views already decoded and stored. A view wrapped
  as `{ view }` or sent as JSON text is refused with how to pass it.
- `src/bin/decode_view.rs`: decode a view from stdin (`--features cli`,
  `--offer views|generative-ui`), printing `ok` or the problem.

## Boundaries

- Depends on: `serde`, `serde_path_to_error`, `schemars`, `specta`, `nutype`,
  `thiserror`.
- Used by: `agent_code_mode` (`execution.views.present`, ExecuteCode's
  description), `ai_tools` (`DisplayResults`), `agent_fold` (view tool
  details and activity cards, built for wasm too).

## Recipes

- Add a generative UI widget: also list its tag in `GENERATIVE_WIDGETS` and
  the definitions only it uses in `GENERATIVE_DEFINITIONS` (`src/offer.rs`),
  and refuse it in `decode.rs`'s `not_offered`;
  `the_present_view_schema_is_pinned` fails while one leaks to `Offer::Views`.
  A doc comment says when to use the widget, when not, and that the widget
  shows the data so prose does not restate it.
- Add a widget: add a `Widget` variant with its doc comment, run
  `just gen-dynamic-ui-types` in `apps/web`, and add its arm to `Render` in
  `apps/web/src/features/dynamic-ui/render.tsx`; the exhaustive `match` fails
  to compile until you do. Give the variant named fields: one newtype variant
  makes specta export the whole `Widget` union as externally tagged.
- Bound a value (a count, a range, a non-empty string): make it a `nutype`
  newtype so an out-of-range value fails to decode, and give the field a
  schemars attribute (`range`, `length`) so the model's schema shows the
  bound. nutype supports only schemars 0.8.

## Checks

- `cargo test -p dynamic_ui`; `the_present_view_schema_is_pinned` and
  `the_generative_ui_schema_is_pinned` snapshot both model-facing schemas
  with insta. The first must not change while generative UI is behind its
  flag: a model without it reads that schema. `ai_tools`'
  `flag_off_texts_are_what_they_were_before_generative_ui` pins it, and
  chat's `DisplayResults` schema, as compact text against files generated
  on main (`display_results/main/`).
- `just gen-dynamic-ui-types` and `just gen-agent-fold-types` (agent_fold's
  activity cards carry the view) in `apps/web`, then commit
  `src/features/dynamic-ui/generated`, `packages/lexical-core/generated`,
  `src/lib/service-clients/service-agent-fold/generated` and
  `packages/sdk/generated/agent-fold`; CI's Check Specta Types step fails when
  they are stale.
- A changed doc comment or description reaches the chat tool types too: run
  `bun run gen-tools` in `apps/web` and commit
  `src/lib/service-clients/service-cognition/generated/tools`.

## Gotchas

- Problems name a place and what belongs there, never what the view holds:
  they reach logs and the model with the failed call. `decode.rs` drops the
  value serde quotes.
- `view.rs`, `query.rs`, `chart.rs`, `widgets.rs` and `format.rs` are exempt
  from `missing_docs`: every doc comment there becomes a description in the
  schema ExecuteCode carries on every turn, so document only what guides the
  model.
- The model's schema is a subset of what decodes: `not` negates a single
  clause there, while decoding takes any expression. A recursive field must
  stay optional or behind a list in the schema, or Gemini rejects every
  request carrying `DisplayResults`; `ai_tools` tests fail when one does not.
  The inlined view schema also sits at Gemini's nesting limit of 30 levels, so a
  type nested one level deeper fails the same tests.
- specta writes `f64` as `number | null`, so the web treats a chart value as
  possibly missing (a gap) though decoding refuses null.
- specta writes an untagged unit variant as a string literal, though serde
  reads it from null: an optional cell is `Option<TableValue>`, never an
  `Empty` variant.
- A pruned schema keeps its order only with `retain`: `serde_json::Map::remove`
  swaps the last key into the hole when `preserve_order` is on.
- Paths stop at an internally tagged widget: serde buffers a tagged variant's
  fields, so a problem inside one names the widget, not the field.
- The browser never validates a view: every path decodes it on the server
  first. Render views only from decoded data (a `DisplayResults` result, a
  presented view's result, a stored activity card), never from the model's
  arguments.

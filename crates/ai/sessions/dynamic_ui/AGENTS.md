# dynamic_ui

The view an agent shows a person (`execution.views.present`, chat's
`DisplayResults`), as the web's dynamic-UI renderer draws it. `View` and
`Widget` are the source of truth: decoding into them (`decode_view`, then
`widgets_problem` for cross-field rules) is the only validation; the model's
JSON Schema comes from schemars and the web's TypeScript from specta.

## Checks

- `the_present_view_schema_is_pinned` snapshots the model-facing schema (insta).
- In `apps/web`: `just gen-dynamic-ui-types` and `just gen-agent-fold-types`,
  then commit every generated dir they touch (CI's Check Specta Types fails on
  stale ones). A changed doc comment also needs `bun run gen-tools`.

## Gotchas

- A new widget needs its arm in `Render`
  (`apps/web/src/features/dynamic-ui/render.tsx`). Give variants named fields:
  one newtype variant makes specta export all of `Widget` externally tagged.
- Bound values as `nutype` newtypes plus a schemars `range`/`length`
  attribute, so the schema shows the bound; nutype supports only schemars 0.8.
- `view.rs`, `query.rs`, `chart.rs` skip `missing_docs`: every doc comment
  there is schema text ExecuteCode carries each turn, so document only what
  guides the model.
- Problems name a place and what belongs there, never what the view holds:
  they reach logs and the model. `decode.rs` drops the value serde quotes.
- The schema is a subset of what decodes. A recursive field stays optional or
  behind a list, or Gemini rejects every `DisplayResults` request; the inlined
  view schema sits at Gemini's 30-level nesting limit. `ai_tools` tests fail
  on either.
- Chart bounds (300 labels, five series) match the saved-query chart. Timeline
  and items-list `channel_message`/`channel_thread` refs must name `channelId`.
- specta writes `f64` as `number | null`, so the web treats a chart value as a
  possible gap though decoding refuses null.
- A problem inside an internally tagged widget names the widget, not the
  field: serde buffers tagged variants' fields.
- The browser never validates a view. Render only decoded data (a
  `DisplayResults` result, a presented view's result, a stored activity card),
  never the model's arguments.

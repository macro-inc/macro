# pptx_engine chart

## What it is

The chart engine: `c:chartSpace` parts parsed into a `ChartModel` and drawn
into scene nodes, with Office's automatic formatting and layout. It is the
seed of the shared Office chart crate (MACRO-8007).

## Scope

- Owns: parsing (`parse.rs`; Office 2016 `cx:` charts in `chartex.rs`,
  their math in `statistics.rs`, treemaps and sunbursts drawn in
  `tiles.rs`), the model, layout (title, legend, plot area, axes, ticks,
  number formats, data labels), and drawing per chart family.
- Not here: graphic frames, user shapes, and clipping → `render/chart.rs`,
  `render/chart_user_shapes.rs`; the chart outline → `inspect/chart.rs`;
  chart edits and the embedded workbook → `edit/chart*.rs`.

## Boundary

- Everything a chart needs from outside its part arrives in `ChartPart`
  (theme, color map, theme override, relationships), plus `FontDb` and
  `ImageSource` for drawing. Never import `model::presentation`,
  `model::shape`, `render::build`, or `inspect` here: this module is to
  move into its own crate once the base layer (xml, path, fonts, color,
  fill, scene) is split out of `pptx_engine`.

## Checks

- Rendering changes go through the corpus ratchet (`just pptx-loop`,
  `tests/corpus/README.md`); a move or refactor must leave every corpus
  fingerprint unchanged (`just rust-test -p pptx_native_engine --test corpus`).
  The generated `charts-office-2016` deck holds every Office 2016 kind
  (built from `chartex/fixtures/`) with text fallbacks, so it is drawn
  natively.

## Gotchas

- An Office 2016 chart with a picture fallback shows that picture
  (PowerPoint's own render); native drawing is for text fallbacks and,
  later, charts we edit. `chartex/test.rs` scores the native render
  against the fallback pictures: that score is the hill-climb target.

- Chart auto-layout constants (`PAD`, `GAP` in `chart.rs`) are heuristics:
  don't tune them against LibreOffice, whose chart layout is its own
  heuristic; that waits for PowerPoint references.

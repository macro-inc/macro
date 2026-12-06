# font_db

## What it is

Part of the document editors (presentations, Word documents, designs): the
font code their engines share. Today it unpacks WOFF and WOFF2 files (what
Google Fonts serves) to plain OpenType. It is meant to grow into the one font
system for `pptx_engine`, `docx_engine` and `fig_engine`: the font database,
substitutes, variable instances, and fonts embedded in documents.

## Start here

- `src/woff.rs`: `to_sfnt`, the only entry point so far.

## Scope

- Owns: decoding font containers to `sfnt` bytes.
- Not here (yet): the font database and substitutes (`pptx_engine::font`),
  embedded-font unwrapping (`pptx_engine::font::embedding`), fig's font
  matching (`fig_engine::text::font`). Move them here rather than adding a
  second copy elsewhere.

## Boundaries

- Depends on: `brotli-decompressor`, `miniz_oxide`.
- Used by: `fig_engine`, `pptx_engine` (and through it `docx_engine`).

## Checks

- `cargo test -p font_db`
- Also `cargo test -p fig_engine` and `cargo test -p pptx_engine`, its callers.

## Gotchas

- It is compiled into the browser engines' wasm modules: keep it wasm-safe
  and off `workspace-hack` (listed in `.config/hakari.toml`'s excludes).
- Decoders return `None` for a damaged file; never panic on font bytes, which
  come from documents and the network.

# font_db

## What it is

Part of the document editors (presentations, Word documents, designs): the
font code their engines share. Today it unpacks WOFF and WOFF2 files (what
Google Fonts serves) and MicroType Express compressed fonts (what PowerPoint
embeds in EOT) to plain OpenType. It is meant to grow into the one font
system for `pptx_engine`, `docx_engine` and `fig_engine`: the font database,
substitutes, variable instances, and fonts embedded in documents.

## Start here

- `src/woff.rs`: `to_sfnt`.
- `src/mtx.rs`: `decompress`, for the font data of a compressed EOT (the EOT
  header itself is read by `pptx_engine::font::embedding`).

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

- `just rust-test -p font_db`
- Also `just rust-test -p fig_engine` and `just rust-test -p pptx_native_engine`, its callers.

## Gotchas

- It is compiled into the browser engines' wasm modules: keep it wasm-safe
  and off `workspace-hack` (listed in `.config/hakari.toml`'s excludes).
- Decoders return `None` for a damaged file; never panic on font bytes, which
  come from documents and the network, and cap what they allocate.
- `src/mtx*` is ported from eotrs/libeot and stays under MPL-2.0 (the file
  headers say so); keep those headers when editing.

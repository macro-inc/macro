# illustrator_engine

The Illustrator (`.ai`) engine behind the web editor, native and WebAssembly.
Read `README.md` first: it has the format background and the module map.

- Third-party code stays limited to small single-purpose libraries; text layout
  shares `fig_engine`'s font registry rather than duplicating it.
- After parser or render changes, run the `ai_render` CLI (`cli` feature): it
  round-trips and fidelity-scores against reference renders.

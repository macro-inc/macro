# prompt

Static prompt fragments composed into AI system prompts: one module per
section, each a `StaticPrompt` (or `ComposedPrompt`) chained with
`StaticPrompt::compose`. Which sections a given agent gets, and per-turn
context, live in `agent` and `agent_harness`. Check: `just rust-test -p agent_prompts`.

## Recipes

- Add a section: `src/<topic>.rs` (+ `src/<topic>.md` for long text) exporting
  `pub static PROMPT: StaticPrompt` → `pub mod` in `src/lib.rs` → compose it
  where the caller builds its prompt.
- Only cross-cutting rules live here. Guidance for one tool goes in its
  description; how an area of Macro works goes in its SDK namespace's `@agent`
  TSDoc block, which `ai_tools` inlines and routed turns load per entity.
  `code_mode.rs` is only the general code-mode section.

## Gotchas

- `src/mention_tags.md` holds the mention-tag rules; keep tool names in
  `mentions.rs`. Agent teammates don't use it: they write chips and cards with
  the SDK's `msg` and `card` (`packages/teammate/behavior/prompt/charter/chips.md`).
- Direct session-aware search and listing stay available in code mode; never
  route conversation work to legacy chat tools or SDK namespaces.
- Code mode reads and edits canvases through `document.canvas()`, never
  `content()` (which misses the shared scene), and sees one by returning
  `images: [await canvas.render()]`.
- The agent-session prompt tells typed `<m-notifications>` system facts from
  user requests and defines the notification-only `<noop/>` contract.
- In-app replies mention routines with `m-document-mention` and
  `blockName: "routine"`; external MCP replies use `/app/routines/<id>` URLs.
- A form for a channel is a poll (one required select question, tally
  visible), posted once as `<m-document-card>` with `blockName: "form"`; the
  card's message reference grants the channel View.
- `src/privacy.rs` is the memory generation privacy policy (the memory judge
  asks its rules as Jev questions).

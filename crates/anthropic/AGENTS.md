# anthropic

The Anthropic Messages API client (`src/client.rs`), its wire types, and a
mapping to the OpenAI `v1/chat/completions` shape (`src/openai/`, feature
`openai`) that the `ai` crate builds requests against. Model selection, pricing
and usage live in `crates/agent`, `crates/ai_billing` and `crates/ai_usage`;
web search and fetch are vendor-neutral tools in `crates/web_search`.

## Checks

- `cargo test -p anthropic`

## Gotchas

- Macro agents offer no Anthropic server tools: the bash and text-editor
  code-execution tools were removed, and only their response wire types remain
  so saved transcripts still render.
- Their old schemas live in `crates/ai_tools/src/schemas/anthropic_tools.rs` as
  frontend-only phantom tools; they are never offered to a model.

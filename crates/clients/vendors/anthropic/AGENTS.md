# anthropic

The Anthropic Messages API client (`src/client.rs`), its wire types, and a
mapping to the OpenAI `v1/chat/completions` shape (`src/openai/`, feature
`openai`) that the `ai` crate builds requests against. Model selection, pricing
and usage live in `crates/ai/primitives/agent_loop`, `crates/billing/ai_billing` and `crates/billing/ai_usage`;
web search and fetch are vendor-neutral tools in `crates/ai/primitives/web_search`.

## Checks

- `just rust-test -p anthropic`

## Gotchas

- Macro agents offer no Anthropic server tools: the bash and text-editor
  code-execution tools were removed, and only their response wire types remain
  so saved transcripts still render.
- Their old schemas live in `crates/ai/primitives/agent_tools/src/schemas/anthropic_tools.rs` as
  frontend-only phantom tools; they are never offered to a model.

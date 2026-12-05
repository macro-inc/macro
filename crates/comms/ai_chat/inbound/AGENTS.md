# ai_chat_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`ai_chat`](../AGENTS.md).

## Map

- `error_response`: HTTP response mapping for chat domain errors.
- `attachment`: Attachment inbound adapter for the chat domain.
- `http`: HTTP-specific inbound adapters: routers, handlers, and extractors.
- `toolset`: AI toolset exposing chat history to agents.

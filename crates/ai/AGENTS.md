# crates/ai

## What it is

AI building blocks: the LLM loop (`agent_loop`), the AI tool registry and toolsets, attachments, embeddings, image generation, yes/no classification (`jev_classifier`), the shown-text check on AI-written text, memory, MCP toolsets, universal input, dictation and web search.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`agent_loop`](agent_loop/AGENTS.md) | Part of AI: the model-agnostic turn runner every AI surface in the product builds on — agent sessions, document AI, and background AI features all run a turn through … |
| [`agent_tools`](agent_tools/AGENTS.md) | Part of AI: assembles every domain crate's AI tool implementations into the one `AsyncToolCollection` every AI surface (chat, agent sessions, MCP) calls through, plus … |
| [`ai_toolset`](ai_toolset/AGENTS.md) | Part of AI: the framework underneath every AI tool in the product — the `AsyncTool` trait, JSON schema generation via `schemars`, per-tool context extraction, and … |
| [`attachment`](attachment/AGENTS.md) | Part of AI: the shared contract for turning a reference to any entity (a document, a channel message, a calendar event) into AI-consumable content, so AI tools and … |
| [`cognition`](cognition/AGENTS.md) | Shared AI generation and named yes/no decisions, exposed as a typed internal client and optional tool adapters. |
| [`cognition/core`](cognition/core/AGENTS.md) (package `cognition_core`) | Part of `cognition`: the domain: models, ports and services. No I/O. |
| [`cognition/inbound`](cognition/inbound/AGENTS.md) (package `cognition_inbound`) | Part of `cognition`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cognition/outbound`](cognition/outbound/AGENTS.md) (package `cognition_outbound`) | Part of `cognition`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`dictation`](dictation/AGENTS.md) | Backs voice dictation in document and chat composers: private, transient audio transcription that validates a recording, transcribes it via Whisper, and returns text — … |
| [`dictation/core`](dictation/core/AGENTS.md) (package `dictation_core`) | Part of `dictation`: the domain: models, ports and services. No I/O. |
| [`dictation/inbound`](dictation/inbound/AGENTS.md) (package `dictation_inbound`) | Part of `dictation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`dictation/outbound`](dictation/outbound/AGENTS.md) (package `dictation_outbound`) | Part of `dictation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `embedding` |  |
| [`image_generation`](image_generation/AGENTS.md) | Belongs to AI tools: generates images from a prompt (with up to three reference images), stores them as static files, and exposes the flow through an AI toolset … |
| [`image_generation/core`](image_generation/core/AGENTS.md) (package `image_generation_core`) | Part of `image_generation`: the domain: models, ports and services. No I/O. |
| [`image_generation/inbound`](image_generation/inbound/AGENTS.md) (package `image_generation_inbound`) | Part of `image_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`image_generation/outbound`](image_generation/outbound/AGENTS.md) (package `image_generation_outbound`) | Part of `image_generation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`jev_classifier`](jev_classifier/AGENTS.md) | Belongs to automations: yes/no classification of arbitrary JSON against a list of questions, backed by a System One decision model (TypeSafe's Jev or Cloudflare Workers … |
| [`jev_classifier/core`](jev_classifier/core/AGENTS.md) (package `jev_classifier_core`) | Part of `jev_classifier`: the domain: models, ports and services. No I/O. |
| [`jev_classifier/outbound`](jev_classifier/outbound/AGENTS.md) (package `jev_classifier_outbound`) | Part of `jev_classifier`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`mcp_toolset`](mcp_toolset/AGENTS.md) | Part of agent sessions / AI tooling. |
| [`memory`](memory/AGENTS.md) | Owns composed AI memory: private explicit preferences, privacy-reviewed professional profiles, and daily activity rolled into calendar weeks, months, and a long-term … |
| [`memory/core`](memory/core/AGENTS.md) (package `memory_core`) | Part of `memory`: the domain: models, ports and services. No I/O. |
| [`memory/inbound`](memory/inbound/AGENTS.md) (package `memory_inbound`) | Part of `memory`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`memory/outbound`](memory/outbound/AGENTS.md) (package `memory_outbound`) | Part of `memory`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`shown_text`](shown_text/AGENTS.md) | Checks for text an AI session writes for a person to read after reading untrusted data such as their mail: one plain line, and no email address, phone number or street … |
| [`universal_input`](universal_input/AGENTS.md) |  |
| [`universal_input/core`](universal_input/core/AGENTS.md) (package `universal_input_core`) | Part of `universal_input`: the domain: models, ports and services. No I/O. |
| [`universal_input/inbound`](universal_input/inbound/AGENTS.md) (package `universal_input_inbound`) | Part of `universal_input`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`universal_input/outbound`](universal_input/outbound/AGENTS.md) (package `universal_input_outbound`) | Part of `universal_input`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`web_search`](web_search/AGENTS.md) | Part of AI tools: web search and page fetch for every agent and the SDK. |
| [`web_search/core`](web_search/core/AGENTS.md) (package `web_search_core`) | Part of `web_search`: the domain: models, ports and services. No I/O. |
| [`web_search/inbound`](web_search/inbound/AGENTS.md) (package `web_search_inbound`) | Part of `web_search`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`web_search/outbound`](web_search/outbound/AGENTS.md) (package `web_search_outbound`) | Part of `web_search`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/ai/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

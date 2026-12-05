# crates/ai

AI building blocks: the LLM loop (`agent_loop`), the AI tool registry and toolsets, attachments, embeddings, image generation, yes/no classification (`jev_classifier`), the shown-text check on AI-written text, memory, MCP toolsets, universal input, dictation and web search.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`agent_loop`](agent_loop/AGENTS.md), [`agent_tools`](agent_tools/AGENTS.md), [`ai_toolset`](ai_toolset/AGENTS.md), [`attachment`](attachment/AGENTS.md), [`cognition`](cognition/AGENTS.md), [`dictation`](dictation/), [`image_generation`](image_generation/), [`jev_classifier`](jev_classifier/AGENTS.md), [`mcp_toolset`](mcp_toolset/AGENTS.md), [`memory`](memory/AGENTS.md), [`shown_text`](shown_text/AGENTS.md), [`universal_input`](universal_input/AGENTS.md), [`web_search`](web_search/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

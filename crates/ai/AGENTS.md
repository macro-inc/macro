# crates/ai

AI and agents. Subgroups: [`primitives`](primitives/AGENTS.md) (the LLM loop,
tools and toolsets, embeddings, memory, MCP, dictation, web search),
[`sessions`](sessions/AGENTS.md) (agent sessions, the harness, prompts,
triggers, the runtime protocol), [`folds`](folds/AGENTS.md) (transcript folds),
[`teammates`](teammates/AGENTS.md) (agent teammates, Macro computers),
[`code_mode`](code_mode/AGENTS.md) (code mode, code execution, skills),
[`routines`](routines/AGENTS.md), [`suggestions`](suggestions/AGENTS.md) and
[`cloud_agents`](cloud_agents/AGENTS.md) (Codex and Cursor cloud agents,
harness registrations, bots). Direct crate: [`macrod`](macrod/AGENTS.md) (the
harness daemon on a person's machine or computer).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Each subgroup's `AGENTS.md` lists its crates; the full table with one line per
crate, and this group's notes (folds), are in [README.md](README.md).

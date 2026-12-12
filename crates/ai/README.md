# crates/ai

## What it is

AI and agents, in one group with eight subgroups and the direct `macrod/` crate:

- `primitives/`: the LLM loop (`agent_loop`), the AI tool registry and toolsets, attachments, embeddings, image generation, yes/no classification (`jev_classifier`), the shown-text check, memory, MCP toolsets, universal input, dictation and web search.
- `sessions/`: agent sessions and their realtime fan-out, the harness that runs agents, the egress proxy for their tool calls, prompts, previews, changes, triggers, the runtime protocol and dynamic UI.
- `folds/`: the transcript folds (`agent_fold` and its wasm build, `claude_fold`, `codex_fold`).
- `teammates/`: agent teammates with their Macro computers (`team_agents`, `teammates_control`, `hosted_runtimes`, `harnessd`), mail, credentials, API keys, git workspaces and the brain gateway.
- `code_mode/`: code mode, code execution and its assets, skills and system skills.
- `routines/`: routines, routine programs and scheduled actions.
- `suggestions/`: suggestions and the hidden sessions that write them.
- `cloud_agents/`: Codex and Cursor cloud agents, harness registrations and bots.

Direct crate: `macrod/` (the `macrod` daemon and its installers, run on a person's machine or Macro computer).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`cloud_agents/bots`](cloud_agents/bots/AGENTS.md) | Part of agent sessions: owns the bot entity itself — models, persistence, ownership (user or team), and HTTP/AI-tool adapters, plus lifecycle events for bot mutations … |
| [`cloud_agents/bots/core`](cloud_agents/bots/core/AGENTS.md) (package `bots_core`) | Part of `bots`: the domain: models, ports and services. No I/O. |
| [`cloud_agents/bots/inbound`](cloud_agents/bots/inbound/AGENTS.md) (package `bots_inbound`) | Part of `bots`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cloud_agents/bots/outbound`](cloud_agents/bots/outbound/AGENTS.md) (package `bots_outbound`) | Part of `bots`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`cloud_agents/codex_cloud_agents`](cloud_agents/codex_cloud_agents/AGENTS.md) | Part of agent sessions: Codex cloud transport and ACP conversations — OAuth/credentials, the OpenAI cloud-task HTTP client, and the ACP adapter used by both the … |
| [`cloud_agents/codex_cloud_agents/cli`](cloud_agents/codex_cloud_agents/cli/AGENTS.md) |  |
| [`cloud_agents/codex_cloud_agents/core`](cloud_agents/codex_cloud_agents/core/AGENTS.md) (package `codex_cloud_agents_core`) | Part of `codex_cloud_agents`: the domain: models, ports and services. No I/O. |
| [`cloud_agents/codex_cloud_agents/inbound`](cloud_agents/codex_cloud_agents/inbound/AGENTS.md) (package `codex_cloud_agents_inbound`) | Part of `codex_cloud_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cloud_agents/codex_cloud_agents/outbound`](cloud_agents/codex_cloud_agents/outbound/AGENTS.md) (package `codex_cloud_agents_outbound`) | Part of `codex_cloud_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`cloud_agents/codex_connection`](cloud_agents/codex_connection/AGENTS.md) | Part of agent sessions: owner-bound Codex OAuth connections — durable device login and encrypted credential storage/rotation for hosted Codex sessions. |
| [`cloud_agents/codex_connection/core`](cloud_agents/codex_connection/core/AGENTS.md) (package `codex_connection_core`) | Part of `codex_connection`: the domain: models, ports and services. No I/O. |
| [`cloud_agents/codex_connection/outbound`](cloud_agents/codex_connection/outbound/AGENTS.md) (package `codex_connection_outbound`) | Part of `codex_connection`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`cloud_agents/cursor_api_key`](cloud_agents/cursor_api_key/AGENTS.md) | Part of agent sessions: a user's Cursor API key — KMS encryption (`cipher`) and row storage (`store`) for the per-user secret `@cursor` sessions run on. |
| [`cloud_agents/cursor_cloud_agents`](cloud_agents/cursor_cloud_agents/AGENTS.md) | Part of agent sessions: an ACP agent backed by Cursor cloud agents — one ACP session is one Cursor *agent*, one `session/prompt` is one Cursor *run*, and the run's SSE … |
| [`cloud_agents/cursor_cloud_agents/cli`](cloud_agents/cursor_cloud_agents/cli/AGENTS.md) |  |
| [`cloud_agents/cursor_cloud_agents/core`](cloud_agents/cursor_cloud_agents/core/AGENTS.md) (package `cursor_cloud_agents_core`) | Part of `cursor_cloud_agents`: the domain: models, ports and services. No I/O. |
| [`cloud_agents/cursor_cloud_agents/inbound`](cloud_agents/cursor_cloud_agents/inbound/AGENTS.md) (package `cursor_cloud_agents_inbound`) | Part of `cursor_cloud_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cloud_agents/cursor_cloud_agents/outbound`](cloud_agents/cursor_cloud_agents/outbound/AGENTS.md) (package `cursor_cloud_agents_outbound`) | Part of `cursor_cloud_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`cloud_agents/harnesses`](cloud_agents/harnesses/AGENTS.md) | Belongs to agent sessions: registration for user-run agent harnesses (macrod), called machines in the product. |
| [`cloud_agents/harnesses/core`](cloud_agents/harnesses/core/AGENTS.md) (package `harnesses_core`) | Part of `harnesses`: the domain: models, ports and services. No I/O. |
| [`cloud_agents/harnesses/inbound`](cloud_agents/harnesses/inbound/AGENTS.md) (package `harnesses_inbound`) | Part of `harnesses`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cloud_agents/harnesses/outbound`](cloud_agents/harnesses/outbound/AGENTS.md) (package `harnesses_outbound`) | Part of `harnesses`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`code_mode/agent_code_mode`](code_mode/agent_code_mode/AGENTS.md) |  |
| [`code_mode/agent_code_mode/core`](code_mode/agent_code_mode/core/AGENTS.md) (package `agent_code_mode_core`) | Part of `agent_code_mode`: the domain: models, ports and services. No I/O. |
| [`code_mode/agent_code_mode/inbound`](code_mode/agent_code_mode/inbound/AGENTS.md) (package `agent_code_mode_inbound`) | Part of `agent_code_mode`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`code_mode/agent_code_mode/outbound`](code_mode/agent_code_mode/outbound/AGENTS.md) (package `agent_code_mode_outbound`) | Part of `agent_code_mode`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`code_mode/code_execution`](code_mode/code_execution/AGENTS.md) | Bounded JavaScript execution contracts and Deno runner for agent code mode. |
| [`code_mode/code_execution/core`](code_mode/code_execution/core/AGENTS.md) (package `code_execution_core`) | Part of agent code mode: the domain half of bounded JavaScript execution. |
| [`code_mode/code_execution/outbound`](code_mode/code_execution/outbound/AGENTS.md) (package `code_execution_outbound`) |  |
| [`code_mode/code_execution_environment`](code_mode/code_execution_environment/AGENTS.md) (packages `code_execution_environment_core`, `code_execution_environment_outbound`) | Where code-mode programs run: the `ExecutionEnvironment` port and its types, and the remote (sandbox service) and in-process adapters composition roots pick. |
| [`code_mode/code_execution_rpc`](code_mode/code_execution_rpc/AGENTS.md) (package `code_execution_rpc`) | The code execution service's gRPC API: proto, the server adapter over an `ExecutionEnvironment`, and `RemoteEnvironment`, the harness's client. |
| [`code_mode/code_execution_sandbox`](code_mode/code_execution_sandbox/AGENTS.md) (package `code_execution_sandbox`) | The code execution service's launcher: single-use bubblewrap sandboxes with a warm pool, cgroup v2 limits, seccomp and Landlock. |
| [`code_mode/code_mode_assets`](code_mode/code_mode_assets/AGENTS.md) | Agent code mode's generated assets: the public SDK and Handlebars bundled for Deno, the agent SDK documentation catalog, the SDK operation catalog (label, method, path … |
| [`code_mode/skills`](code_mode/skills/AGENTS.md) | Part of the agent sessions feature. |
| [`code_mode/skills/core`](code_mode/skills/core/AGENTS.md) (package `skills_core`) | Part of `skills`: the domain: models, ports and services. No I/O. |
| [`code_mode/skills/inbound`](code_mode/skills/inbound/AGENTS.md) (package `skills_inbound`) | Part of `skills`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`code_mode/skills/outbound`](code_mode/skills/outbound/AGENTS.md) (package `skills_outbound`) | Part of `skills`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`code_mode/system_skills`](code_mode/system_skills/AGENTS.md) | Agent skills: Macro's built-in skills, available to every user. |
| [`folds/agent_fold`](folds/agent_fold/AGENTS.md) | Core to the agent sessions feature: collapses an agent session's raw ACP/ARP protocol log into the renderable message vocabulary every caller (harness, web, exports) … |
| [`folds/agent_fold/cli`](folds/agent_fold/cli/AGENTS.md) |  |
| [`folds/agent_fold/core`](folds/agent_fold/core/AGENTS.md) (package `agent_fold_core`) | Part of `agent_fold`: the domain: models, ports and services. No I/O. |
| [`folds/agent_fold/inbound`](folds/agent_fold/inbound/AGENTS.md) (package `agent_fold_inbound`) | Part of `agent_fold`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`folds/agent_fold_wasm`](folds/agent_fold_wasm/AGENTS.md) | The browser build of `agent_fold` (the agent transcript fold the web app runs in a worker). |
| [`folds/claude_fold`](folds/claude_fold/AGENTS.md) |  |
| [`folds/codex_fold`](folds/codex_fold/AGENTS.md) |  |
| [`macrod`](macrod/AGENTS.md) (package `macrod`) | Part of agent sessions: `macrod`, the agent harness daemon operators run on their own machine — serves a registered harness's agent sessions, bridges the local ACP … |
| [`primitives/agent_loop`](primitives/agent_loop/AGENTS.md) | Part of AI: the model-agnostic turn runner every AI surface in the product builds on — agent sessions, document AI, and background AI features all run a turn through … |
| [`primitives/agent_tools`](primitives/agent_tools/AGENTS.md) | Part of AI: assembles every domain crate's AI tool implementations into the one `AsyncToolCollection` every AI surface (chat, agent sessions, MCP) calls through, plus … |
| [`primitives/ai_toolset`](primitives/ai_toolset/AGENTS.md) | Part of AI: the framework underneath every AI tool in the product — the `AsyncTool` trait, JSON schema generation via `schemars`, per-tool context extraction, and … |
| [`primitives/attachment`](primitives/attachment/AGENTS.md) | Part of AI: the shared contract for turning a reference to any entity (a document, a channel message, a calendar event) into AI-consumable content, so AI tools and … |
| [`primitives/cognition`](primitives/cognition/AGENTS.md) | Shared AI generation and named yes/no decisions, exposed as a typed internal client and optional tool adapters. |
| [`primitives/cognition/core`](primitives/cognition/core/AGENTS.md) (package `cognition_core`) | Part of `cognition`: the domain: models, ports and services. No I/O. |
| [`primitives/cognition/inbound`](primitives/cognition/inbound/AGENTS.md) (package `cognition_inbound`) | Part of `cognition`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/cognition/outbound`](primitives/cognition/outbound/AGENTS.md) (package `cognition_outbound`) | Part of `cognition`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/dictation`](primitives/dictation/) | Backs voice dictation in document and chat composers: private, transient audio transcription that validates a recording, transcribes it via Whisper, and returns text — … |
| [`primitives/dictation/core`](primitives/dictation/core/) (package `dictation_core`) | Part of `dictation`: the domain: models, ports and services. No I/O. |
| [`primitives/dictation/inbound`](primitives/dictation/inbound/) (package `dictation_inbound`) | Part of `dictation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/dictation/outbound`](primitives/dictation/outbound/) (package `dictation_outbound`) | Part of `dictation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/embedding`](primitives/embedding/AGENTS.md) |  |
| [`primitives/image_generation`](primitives/image_generation/) | Belongs to AI tools: generates images from a prompt (with up to three reference images), stores them as static files, and exposes the flow through an AI toolset … |
| [`primitives/image_generation/core`](primitives/image_generation/core/) (package `image_generation_core`) | Part of `image_generation`: the domain: models, ports and services. No I/O. |
| [`primitives/image_generation/inbound`](primitives/image_generation/inbound/) (package `image_generation_inbound`) | Part of `image_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/image_generation/outbound`](primitives/image_generation/outbound/) (package `image_generation_outbound`) | Part of `image_generation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/jev_classifier`](primitives/jev_classifier/AGENTS.md) | Belongs to automations: yes/no classification of arbitrary JSON against a list of questions, backed by a System One decision model (TypeSafe's Jev or Cloudflare Workers … |
| [`primitives/jev_classifier/core`](primitives/jev_classifier/core/AGENTS.md) (package `jev_classifier_core`) | Part of `jev_classifier`: the domain: models, ports and services. No I/O. |
| [`primitives/jev_classifier/outbound`](primitives/jev_classifier/outbound/AGENTS.md) (package `jev_classifier_outbound`) | Part of `jev_classifier`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/mcp_toolset`](primitives/mcp_toolset/AGENTS.md) | Part of agent sessions / AI tooling. |
| [`primitives/memory`](primitives/memory/AGENTS.md) | Owns composed AI memory: private explicit preferences, privacy-reviewed professional profiles, and daily activity rolled into calendar weeks, months, and a long-term … |
| [`primitives/memory/core`](primitives/memory/core/AGENTS.md) (package `memory_core`) | Part of `memory`: the domain: models, ports and services. No I/O. |
| [`primitives/memory/inbound`](primitives/memory/inbound/AGENTS.md) (package `memory_inbound`) | Part of `memory`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/memory/outbound`](primitives/memory/outbound/AGENTS.md) (package `memory_outbound`) | Part of `memory`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/message_translation`](primitives/message_translation/AGENTS.md) | Display-only translation of channel messages and emails, hosted by cognition. |
| [`primitives/message_translation/core`](primitives/message_translation/core/AGENTS.md) (package `message_translation_core`) | Part of `message_translation`: the domain: models, ports and services. No I/O. |
| [`primitives/message_translation/inbound`](primitives/message_translation/inbound/AGENTS.md) (package `message_translation_inbound`) | Part of `message_translation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/message_translation/outbound`](primitives/message_translation/outbound/AGENTS.md) (package `message_translation_outbound`) | Part of `message_translation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/shown_text`](primitives/shown_text/AGENTS.md) | Checks for text an AI session writes for a person to read after reading untrusted data such as their mail: one plain line, and no email address, phone number or street … |
| [`primitives/universal_input`](primitives/universal_input/AGENTS.md) |  |
| [`primitives/universal_input/core`](primitives/universal_input/core/AGENTS.md) (package `universal_input_core`) | Part of `universal_input`: the domain: models, ports and services. No I/O. |
| [`primitives/universal_input/inbound`](primitives/universal_input/inbound/AGENTS.md) (package `universal_input_inbound`) | Part of `universal_input`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/universal_input/outbound`](primitives/universal_input/outbound/AGENTS.md) (package `universal_input_outbound`) | Part of `universal_input`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`primitives/web_search`](primitives/web_search/AGENTS.md) | Part of AI tools: web search and page fetch for every agent and the SDK. |
| [`primitives/web_search/core`](primitives/web_search/core/AGENTS.md) (package `web_search_core`) | Part of `web_search`: the domain: models, ports and services. No I/O. |
| [`primitives/web_search/inbound`](primitives/web_search/inbound/AGENTS.md) (package `web_search_inbound`) | Part of `web_search`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`primitives/web_search/outbound`](primitives/web_search/outbound/AGENTS.md) (package `web_search_outbound`) | Part of `web_search`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`routines/routine_program`](routines/routine_program/AGENTS.md) | Routines: the typed program a routine runs. |
| [`routines/routines`](routines/routines/AGENTS.md) | Part of the agent sessions feature. |
| [`routines/routines/core`](routines/routines/core/AGENTS.md) (package `routines_core`) | Part of `routines`: the domain: models, ports and services. No I/O. |
| [`routines/routines/inbound`](routines/routines/inbound/AGENTS.md) (package `routines_inbound`) | Part of `routines`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`routines/routines/outbound`](routines/routines/outbound/AGENTS.md) (package `routines_outbound`) | Part of `routines`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`routines/scheduled_action`](routines/scheduled_action/AGENTS.md) | Serves agent sessions' automations ("routines"): the reusable domain and adapters for scheduled and event-triggered agent automations — cron-style schedules plus … |
| [`routines/scheduled_action/core`](routines/scheduled_action/core/AGENTS.md) (package `scheduled_action_core`) | Part of `scheduled_action`: the domain: models, ports and services. No I/O. |
| [`routines/scheduled_action/inbound`](routines/scheduled_action/inbound/AGENTS.md) (package `scheduled_action_inbound`) | Part of `scheduled_action`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`routines/scheduled_action/outbound`](routines/scheduled_action/outbound/AGENTS.md) (package `scheduled_action_outbound`) | Part of `scheduled_action`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_changes`](sessions/agent_changes/) | Part of agent sessions: after each turn, reviews the GitHub pull request linked to a coding-agent session and captures per-file diff facts, the patch, and a summary, so … |
| [`sessions/agent_changes/core`](sessions/agent_changes/core/) (package `agent_changes_core`) | Part of `agent_changes`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_changes/inbound`](sessions/agent_changes/inbound/) (package `agent_changes_inbound`) | Part of `agent_changes`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_changes/outbound`](sessions/agent_changes/outbound/) (package `agent_changes_outbound`) | Part of `agent_changes`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_egress`](sessions/agent_egress/AGENTS.md) | Part of agent sessions: the egress proxy for agent sessions' MCP tool calls and upstream credentials, the security boundary for sandboxed coding agents. |
| [`sessions/agent_egress/core`](sessions/agent_egress/core/AGENTS.md) (package `agent_egress_core`) | Part of `agent_egress`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_egress/inbound`](sessions/agent_egress/inbound/AGENTS.md) (package `agent_egress_inbound`) | Part of `agent_egress`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_egress/outbound`](sessions/agent_egress/outbound/AGENTS.md) (package `agent_egress_outbound`) | Part of `agent_egress`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_harness`](sessions/agent_harness/AGENTS.md) | Part of agent sessions: orchestrates sandboxed coding-agent sessions end to end — provisioning containers, speaking to each coding-agent runtime (Cursor, Codex), routing … |
| [`sessions/agent_harness/container/sidecar`](sessions/agent_harness/container/sidecar/AGENTS.md) |  |
| [`sessions/agent_harness/core`](sessions/agent_harness/core/AGENTS.md) (package `agent_harness_core`) | Part of `agent_harness`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_harness/inbound`](sessions/agent_harness/inbound/AGENTS.md) (package `agent_harness_inbound`) | Part of `agent_harness`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_harness/outbound`](sessions/agent_harness/outbound/AGENTS.md) (package `agent_harness_outbound`) | Part of `agent_harness`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_inmem`](sessions/agent_inmem/AGENTS.md) | Part of agent sessions: the lightweight alternative to `agent_harness`'s sandboxed containers — serves the agent side of ACP in-process, running the same agentic loop … |
| [`sessions/agent_inmem/core`](sessions/agent_inmem/core/AGENTS.md) (package `agent_inmem_core`) | Part of `agent_inmem`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_inmem/inbound`](sessions/agent_inmem/inbound/AGENTS.md) (package `agent_inmem_inbound`) | Part of `agent_inmem`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_inmem/outbound`](sessions/agent_inmem/outbound/AGENTS.md) (package `agent_inmem_outbound`) | Part of `agent_inmem`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_preview`](sessions/agent_preview/AGENTS.md) | Part of agent sessions: lets an agent session's dev server be viewed live by other people. |
| [`sessions/agent_preview/core`](sessions/agent_preview/core/AGENTS.md) (package `agent_preview_core`) | Part of `agent_preview`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_preview/inbound`](sessions/agent_preview/inbound/AGENTS.md) (package `agent_preview_inbound`) | Part of `agent_preview`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_preview/outbound`](sessions/agent_preview/outbound/AGENTS.md) (package `agent_preview_outbound`) | Part of `agent_preview`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_prompts`](sessions/agent_prompts/AGENTS.md) | Part of the agent sessions feature. |
| [`sessions/agent_runtime_protocol`](sessions/agent_runtime_protocol/AGENTS.md) | Part of agent sessions: the outer wire protocol every coding-agent transport (sandboxed containers, in-process, and the Cursor/Codex cloud-agent adapters) speaks — … |
| [`sessions/agent_runtime_protocol/core`](sessions/agent_runtime_protocol/core/AGENTS.md) (package `agent_runtime_protocol_core`) | Part of `agent_runtime_protocol`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_runtime_protocol/outbound`](sessions/agent_runtime_protocol/outbound/AGENTS.md) (package `agent_runtime_protocol_outbound`) | Part of `agent_runtime_protocol`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_session`](sessions/agent_session/AGENTS.md) | Part of agent sessions: the coding-agent session entity itself — lifecycle, control, sharing, and the Postgres/HTTP surface every agent-harness consumer talks to. |
| [`sessions/agent_session/cli`](sessions/agent_session/cli/AGENTS.md) |  |
| [`sessions/agent_session/core`](sessions/agent_session/core/AGENTS.md) (package `agent_session_core`) | Part of `agent_session`: models, ports and services. No direct concrete I/O. |
| [`sessions/agent_session/inbound`](sessions/agent_session/inbound/AGENTS.md) (package `agent_session_inbound`) | Part of `agent_session`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`sessions/agent_session/outbound`](sessions/agent_session/outbound/AGENTS.md) (package `agent_session_outbound`) | Part of `agent_session`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_session_realtime`](sessions/agent_session_realtime/AGENTS.md) | Part of agent sessions: fans out newly appended agent session log frames, from the harness' Redis Stream to whoever is subscribed over GraphQL, so an open session view … |
| [`sessions/agent_session_realtime/core`](sessions/agent_session_realtime/core/AGENTS.md) (package `agent_session_realtime_core`) | Part of `agent_session_realtime`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_session_realtime/outbound`](sessions/agent_session_realtime/outbound/AGENTS.md) (package `agent_session_realtime_outbound`) | Part of `agent_session_realtime`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/agent_trigger`](sessions/agent_trigger/AGENTS.md) | Part of agent sessions: decides whether a posted channel message, task assignment, or project assignment should start an agent session, and assembles the prompt context … |
| [`sessions/agent_trigger/core`](sessions/agent_trigger/core/AGENTS.md) (package `agent_trigger_core`) | Part of `agent_trigger`: the domain: models, ports and services. No I/O. |
| [`sessions/agent_trigger/outbound`](sessions/agent_trigger/outbound/AGENTS.md) (package `agent_trigger_outbound`) | Part of `agent_trigger`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`sessions/dynamic_ui`](sessions/dynamic_ui/AGENTS.md) | The view an agent shows a person (`execution.views.present` in agent sessions, `DisplayResults` in chat), as the web's dynamic-UI renderer draws it. |
| [`suggestions/suggestion_generation`](suggestions/suggestion_generation/AGENTS.md) | Generations for Suggestions and routine suggestions: runs of hidden agent sessions, at onboarding, in each person's night and when they ask for fresh suggestions, that … |
| [`suggestions/suggestion_generation/core`](suggestions/suggestion_generation/core/AGENTS.md) (package `suggestion_generation_core`) | Part of `suggestion_generation`: the domain: models, ports and services. No I/O. |
| [`suggestions/suggestion_generation/inbound`](suggestions/suggestion_generation/inbound/AGENTS.md) (package `suggestion_generation_inbound`) | Part of `suggestion_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`suggestions/suggestion_generation/outbound`](suggestions/suggestion_generation/outbound/AGENTS.md) (package `suggestion_generation_outbound`) | Part of `suggestion_generation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`suggestions/suggestions`](suggestions/suggestions/AGENTS.md) | Suggestions: each person's feed of proactive suggestions (a prompt to run, a note about specific items, or a routine suggestion), written and managed by hidden … |
| [`suggestions/suggestions/core`](suggestions/suggestions/core/AGENTS.md) (package `suggestions_core`) | Part of `suggestions`: the domain: models, ports and services. No I/O. |
| [`suggestions/suggestions/inbound`](suggestions/suggestions/inbound/AGENTS.md) (package `suggestions_inbound`) | Part of `suggestions`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`suggestions/suggestions/outbound`](suggestions/suggestions/outbound/AGENTS.md) (package `suggestions_outbound`) | Part of `suggestions`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`suggestions/suggestions_db_utils`](suggestions/suggestions_db_utils/AGENTS.md) | Transactional helpers for the `suggestion` tables, for writes that commit with another crate's: routine suggestions (`crates/ai/routines/scheduled_action`) keep, dismiss, retire and … |
| [`teammates/agent_api_keys`](teammates/agent_api_keys/AGENTS.md) | Part of agents: an agent's own Anthropic or OpenAI API key. |
| [`teammates/agent_api_keys/core`](teammates/agent_api_keys/core/AGENTS.md) (package `agent_api_keys_core`) | Part of `agent_api_keys`: the domain: models, ports and services. No I/O. |
| [`teammates/agent_api_keys/outbound`](teammates/agent_api_keys/outbound/AGENTS.md) (package `agent_api_keys_outbound`) | Part of `agent_api_keys`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/agent_approval_events`](teammates/agent_approval_events/AGENTS.md) |  |
| [`teammates/agent_approvals`](teammates/agent_approvals/AGENTS.md) |  |
| [`teammates/agent_approvals/core`](teammates/agent_approvals/core/) |  |
| [`teammates/agent_approvals/inbound`](teammates/agent_approvals/inbound/) |  |
| [`teammates/agent_approvals/outbound`](teammates/agent_approvals/outbound/) |  |
| [`teammates/agent_credentials`](teammates/agent_credentials/AGENTS.md) | Validated bootstrap credentials shared by agent git, team-agent provisioning and the standalone brain gateway, and the agent teammates rollout for agent accounts. |
| [`teammates/agent_git`](teammates/agent_git/AGENTS.md) | Agent teammates (`docs/design/agent-teammates.md`, "The repo"): exactly one bare git repo per agent user, served over smart HTTP behind Macro auth, plus the internal … |
| [`teammates/agent_git/core`](teammates/agent_git/core/AGENTS.md) (package `agent_git_core`) | Part of `agent_git`: the domain: models, ports and services. No I/O. |
| [`teammates/agent_git/inbound`](teammates/agent_git/inbound/AGENTS.md) (package `agent_git_inbound`) | Part of `agent_git`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teammates/agent_git/outbound`](teammates/agent_git/outbound/AGENTS.md) (package `agent_git_outbound`) | Part of `agent_git`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/agent_mail_events`](teammates/agent_mail_events/AGENTS.md) | Kafka event models for the `macro.agent_mail` topic: facts about an agent teammate's own mailbox. |
| [`teammates/agent_mail_realtime`](teammates/agent_mail_realtime/AGENTS.md) | Live fan-out of `macro.agent_mail` hints to this process's GraphQL subscribers, keyed by agent. |
| [`teammates/agent_mail_realtime/core`](teammates/agent_mail_realtime/core/AGENTS.md) (package `agent_mail_realtime_core`) | Part of `agent_mail_realtime`: the domain: models, ports and services. No I/O. |
| [`teammates/agent_mail_realtime/inbound`](teammates/agent_mail_realtime/inbound/AGENTS.md) (package `agent_mail_realtime_inbound`) | Part of `agent_mail_realtime`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teammates/agent_mailbox`](teammates/agent_mailbox/AGENTS.md) |  |
| [`teammates/agent_mailbox/cli`](teammates/agent_mailbox/cli/AGENTS.md) |  |
| [`teammates/agent_mailbox/core`](teammates/agent_mailbox/core/AGENTS.md) |  |
| [`teammates/agent_mailbox/inbound`](teammates/agent_mailbox/inbound/AGENTS.md) |  |
| [`teammates/agent_mailbox/outbound`](teammates/agent_mailbox/outbound/AGENTS.md) |  |
| [`teammates/brain_gateway`](teammates/brain_gateway/AGENTS.md) | Part of agent teammates: the harness routes a teammate's brain (Pi, in `@macro-inc/teammate`) calls for providers other than Anthropic, on Macro credits: `/brain/openai/v1/responses` and … |
| [`teammates/brain_gateway/core`](teammates/brain_gateway/core/AGENTS.md) (package `brain_gateway_core`) | Part of `brain_gateway`: the domain: models, ports and services. No I/O. |
| [`teammates/brain_gateway/inbound`](teammates/brain_gateway/inbound/AGENTS.md) (package `brain_gateway_inbound`) | Part of `brain_gateway`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teammates/brain_gateway/outbound`](teammates/brain_gateway/outbound/AGENTS.md) (package `brain_gateway_outbound`) | Part of `brain_gateway`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/computer_screen`](teammates/computer_screen/AGENTS.md) | Computer screen frame and live-view storage for agent sessions. |
| [`teammates/computer_screen/core`](teammates/computer_screen/core/AGENTS.md) (package `computer_screen_core`) | Part of `computer_screen`: the domain: models, ports and services. No I/O. |
| [`teammates/computer_screen/outbound`](teammates/computer_screen/outbound/AGENTS.md) (package `computer_screen_outbound`) | Part of `computer_screen`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/harnessd`](teammates/harnessd/AGENTS.md) | The agent sign-in daemon baked into the Macro computer image (computers). |
| [`teammates/harnessd_protocol`](teammates/harnessd_protocol/AGENTS.md) | The wire types of `harnessd`, the agent sign-in daemon on a Macro computer: JSON lines the control plane writes to `harnessd` over `Fleet::exec`, and the lines it … |
| [`teammates/hosted_runtimes`](teammates/hosted_runtimes/AGENTS.md) | Macro computers: hosted VMs a team buys, each running macrod so it shows up in Settings → Runtimes like a paired machine. |
| [`teammates/hosted_runtimes/cli`](teammates/hosted_runtimes/cli/AGENTS.md) |  |
| [`teammates/hosted_runtimes/core`](teammates/hosted_runtimes/core/AGENTS.md) (package `hosted_runtimes_core`) | Part of `hosted_runtimes`: the domain: models, ports and services. No I/O. |
| [`teammates/hosted_runtimes/inbound`](teammates/hosted_runtimes/inbound/AGENTS.md) (package `hosted_runtimes_inbound`) | Part of `hosted_runtimes`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teammates/hosted_runtimes/outbound`](teammates/hosted_runtimes/outbound/AGENTS.md) (package `hosted_runtimes_outbound`) | Part of `hosted_runtimes`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/team_agents`](teammates/team_agents/AGENTS.md) | Agent teammates: AI members of a team, each a real Macro account with its own Macro computer and workspace repository, behind the `enable-agent-teammates` PostHog flag. |
| [`teammates/team_agents/core`](teammates/team_agents/core/AGENTS.md) (package `team_agents_core`) | Part of `team_agents`: the domain: models, ports and services. No I/O. |
| [`teammates/team_agents/inbound`](teammates/team_agents/inbound/AGENTS.md) (package `team_agents_inbound`) | Part of `team_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teammates/team_agents/outbound`](teammates/team_agents/outbound/AGENTS.md) (package `team_agents_outbound`) | Part of `team_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/teammate_events`](teammates/teammate_events/AGENTS.md) | One durable, ordered log per agent teammate of the server-side events that wake it (core + outbound). |
| [`teammates/teammate_guest_protocol`](teammates/teammate_guest_protocol/AGENTS.md) | Part of agent teammates: the typed protocol between the harness and the teammate guest daemon (commands, frames, runtime updates). |
| [`teammates/teammate_work_log`](teammates/teammate_work_log/AGENTS.md) | Part of agent teammates: what a teammate did, for the Activity tab of its DM. |
| [`teammates/teammate_work_log/core`](teammates/teammate_work_log/core/AGENTS.md) (package `teammate_work_log_core`) | Part of `teammate_work_log`: the domain: models, ports and services. No I/O. |
| [`teammates/teammate_work_log/outbound`](teammates/teammate_work_log/outbound/AGENTS.md) (package `teammate_work_log_outbound`) | Part of `teammate_work_log`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates/teammates_control`](teammates/teammates_control/AGENTS.md) | Part of agent teammates: the control plane, one typed `AdminCommand` served at `POST /internal/admin` and sent by `teammates_admin`. |
| [`teammates/teammates_control/core`](teammates/teammates_control/core/) (package `teammates_control_core`) | Part of `teammates_control`: the command, dispatch, audit record, error and the `runtime` area over `hosted_runtimes_core`. No I/O. |
| [`teammates/teammates_control/inbound`](teammates/teammates_control/inbound/) (package `teammates_control_inbound`) | Part of `teammates_control`: the `POST /internal/admin` route. |
| [`teammates/teammates_control/outbound`](teammates/teammates_control/outbound/) (package `teammates_control_outbound`) | Part of `teammates_control`: the `teammates_admin_audit` log in MacroDB. |

## Recipes

- Add a crate here: create `crates/ai/<subgroup>/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above and to its subgroup's
  `AGENTS.md`.

## Folds

`agent_fold`, `claude_fold` and `codex_fold` are pure, deterministic folds
that turn agent transcripts into Macro messages. Keep filesystem tailing, process control, transport,
credentials and session ownership in their adapters.

- `claude_fold`: Claude Code JSONL to ACP updates and turn facts.
- `codex_fold`: Codex rollout JSONL to ACP updates and turn facts.
- `agent_fold`: ACP protocol frames to Macro messages and lifecycle events;
  also built to wasm for the web app.

Native folds implement `agent_fold_core::transcript::Fold`. Their fixtures
are synthetic transcripts with pinned output snapshots, plus sanitized
excerpts of real transcripts for regressions. Runtime adapters consume the
same events; there is no separate parsing implementation in macrod.

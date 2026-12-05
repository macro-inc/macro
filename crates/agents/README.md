# crates/agents

## What it is

Agent sessions: sessions and their realtime fan-out, the harness that runs agents, triggers, bots and harness registrations, Codex and Cursor cloud agents, agent teammates with their Macro computers (`team_agents`, `hosted_runtimes`, `harnessd`), their credentials and git workspaces, suggestions and the hidden sessions that write them, routines and scheduled actions, skills, prompts, code execution and code mode, dynamic UI, and the transcript folds (`agent_fold`, `claude_fold`, `codex_fold`). The macrod daemon and its installers are `crates/agents/macrod`.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`agent_api_keys`](agent_api_keys/AGENTS.md) | Part of agents: an agent's own Anthropic or OpenAI API key. |
| [`agent_api_keys/core`](agent_api_keys/core/AGENTS.md) (package `agent_api_keys_core`) | Part of `agent_api_keys`: the domain: models, ports and services. No I/O. |
| [`agent_api_keys/outbound`](agent_api_keys/outbound/AGENTS.md) (package `agent_api_keys_outbound`) | Part of `agent_api_keys`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_changes`](agent_changes/) | Part of agent sessions: after each turn, reviews the GitHub pull request linked to a coding-agent session and captures per-file diff facts, the patch, and a summary, so … |
| [`agent_changes/core`](agent_changes/core/) (package `agent_changes_core`) | Part of `agent_changes`: the domain: models, ports and services. No I/O. |
| [`agent_changes/inbound`](agent_changes/inbound/) (package `agent_changes_inbound`) | Part of `agent_changes`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_changes/outbound`](agent_changes/outbound/) (package `agent_changes_outbound`) | Part of `agent_changes`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_code_mode`](agent_code_mode/AGENTS.md) |  |
| [`agent_code_mode/core`](agent_code_mode/core/AGENTS.md) (package `agent_code_mode_core`) | Part of `agent_code_mode`: the domain: models, ports and services. No I/O. |
| [`agent_code_mode/inbound`](agent_code_mode/inbound/AGENTS.md) (package `agent_code_mode_inbound`) | Part of `agent_code_mode`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_code_mode/outbound`](agent_code_mode/outbound/AGENTS.md) (package `agent_code_mode_outbound`) | Part of `agent_code_mode`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_credentials`](agent_credentials/AGENTS.md) | Validated bootstrap credentials shared by agent git, team-agent provisioning and the standalone brain gateway, and the agent teammates rollout for agent accounts. |
| [`agent_egress`](agent_egress/AGENTS.md) | Part of agent sessions: the security boundary for sandboxed coding agents. |
| [`agent_egress/core`](agent_egress/core/AGENTS.md) (package `agent_egress_core`) | Part of `agent_egress`: the domain: models, ports and services. No I/O. |
| [`agent_egress/inbound`](agent_egress/inbound/AGENTS.md) (package `agent_egress_inbound`) | Part of `agent_egress`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_egress/outbound`](agent_egress/outbound/AGENTS.md) (package `agent_egress_outbound`) | Part of `agent_egress`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_fold`](agent_fold/AGENTS.md) | Core to the agent sessions feature: collapses an agent session's raw ACP/ARP protocol log into the renderable message vocabulary every caller (harness, web, exports) … |
| [`agent_fold/core`](agent_fold/core/AGENTS.md) (package `agent_fold_core`) | Part of `agent_fold`: the domain: models, ports and services. No I/O. |
| [`agent_fold/inbound`](agent_fold/inbound/AGENTS.md) (package `agent_fold_inbound`) | Part of `agent_fold`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_fold`](agent_fold_wasm/AGENTS.md) | The browser build of `agent_fold` (the agent transcript fold the web app runs in a worker). |
| [`agent_git`](agent_git/AGENTS.md) | Agent teammates (`docs/design/agent-teammates.md`, "The repo"): exactly one bare git repo per agent user, served over smart HTTP behind Macro auth, plus the internal … |
| [`agent_git/core`](agent_git/core/AGENTS.md) (package `agent_git_core`) | Part of `agent_git`: the domain: models, ports and services. No I/O. |
| [`agent_git/inbound`](agent_git/inbound/AGENTS.md) (package `agent_git_inbound`) | Part of `agent_git`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_git/outbound`](agent_git/outbound/AGENTS.md) (package `agent_git_outbound`) | Part of `agent_git`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_harness`](agent_harness/AGENTS.md) | Part of agent sessions: orchestrates sandboxed coding-agent sessions end to end — provisioning containers, speaking to each coding-agent runtime (Cursor, Codex), routing … |
| [`agent_harness/core`](agent_harness/core/AGENTS.md) (package `agent_harness_core`) | Part of `agent_harness`: the domain: models, ports and services. No I/O. |
| [`agent_harness/inbound`](agent_harness/inbound/AGENTS.md) (package `agent_harness_inbound`) | Part of `agent_harness`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_harness/outbound`](agent_harness/outbound/AGENTS.md) (package `agent_harness_outbound`) | Part of `agent_harness`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_inmem`](agent_inmem/AGENTS.md) | Part of agent sessions: the lightweight alternative to `agent_harness`'s sandboxed containers — serves the agent side of ACP in-process, running the same agentic loop … |
| [`agent_inmem/core`](agent_inmem/core/AGENTS.md) (package `agent_inmem_core`) | Part of `agent_inmem`: the domain: models, ports and services. No I/O. |
| [`agent_inmem/inbound`](agent_inmem/inbound/AGENTS.md) (package `agent_inmem_inbound`) | Part of `agent_inmem`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_inmem/outbound`](agent_inmem/outbound/AGENTS.md) (package `agent_inmem_outbound`) | Part of `agent_inmem`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_mail_events`](agent_mail_events/AGENTS.md) | Kafka event models for the `macro.agent_mail` topic: facts about an agent teammate's own mailbox. |
| [`agent_mail_realtime`](agent_mail_realtime/AGENTS.md) | Live fan-out of `macro.agent_mail` hints to this process's GraphQL subscribers, keyed by agent. |
| [`agent_mail_realtime/core`](agent_mail_realtime/core/AGENTS.md) (package `agent_mail_realtime_core`) | Part of `agent_mail_realtime`: the domain: models, ports and services. No I/O. |
| [`agent_mail_realtime/inbound`](agent_mail_realtime/inbound/AGENTS.md) (package `agent_mail_realtime_inbound`) | Part of `agent_mail_realtime`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_preview`](agent_preview/AGENTS.md) | Part of agent sessions: lets an agent session's dev server be viewed live by other people. |
| [`agent_preview/core`](agent_preview/core/AGENTS.md) (package `agent_preview_core`) | Part of `agent_preview`: the domain: models, ports and services. No I/O. |
| [`agent_preview/inbound`](agent_preview/inbound/AGENTS.md) (package `agent_preview_inbound`) | Part of `agent_preview`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_preview/outbound`](agent_preview/outbound/AGENTS.md) (package `agent_preview_outbound`) | Part of `agent_preview`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_prompts`](agent_prompts/AGENTS.md) | Part of the agent sessions feature. |
| [`agent_runtime_protocol`](agent_runtime_protocol/AGENTS.md) | Part of agent sessions: the outer wire protocol every coding-agent transport (sandboxed containers, in-process, and the Cursor/Codex cloud-agent adapters) speaks — … |
| [`agent_runtime_protocol/core`](agent_runtime_protocol/core/AGENTS.md) (package `agent_runtime_protocol_core`) | Part of `agent_runtime_protocol`: the domain: models, ports and services. No I/O. |
| [`agent_runtime_protocol/outbound`](agent_runtime_protocol/outbound/AGENTS.md) (package `agent_runtime_protocol_outbound`) | Part of `agent_runtime_protocol`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_session`](agent_session/AGENTS.md) | Part of agent sessions: the coding-agent session entity itself — lifecycle, control, sharing, and the Postgres/HTTP surface every agent-harness consumer talks to. |
| [`agent_session/core`](agent_session/core/AGENTS.md) (package `agent_session_core`) | Part of `agent_session`: models, ports and services. No direct concrete I/O. |
| [`agent_session/inbound`](agent_session/inbound/AGENTS.md) (package `agent_session_inbound`) | Part of `agent_session`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`agent_session/outbound`](agent_session/outbound/AGENTS.md) (package `agent_session_outbound`) | Part of `agent_session`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_session_realtime`](agent_session_realtime/AGENTS.md) | Part of agent sessions: fans out newly appended agent session log frames, from the harness' Redis Stream to whoever is subscribed over GraphQL, so an open session view … |
| [`agent_session_realtime/core`](agent_session_realtime/core/AGENTS.md) (package `agent_session_realtime_core`) | Part of `agent_session_realtime`: the domain: models, ports and services. No I/O. |
| [`agent_session_realtime/outbound`](agent_session_realtime/outbound/AGENTS.md) (package `agent_session_realtime_outbound`) | Part of `agent_session_realtime`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`agent_trigger`](agent_trigger/AGENTS.md) | Part of agent sessions: decides whether a posted channel message, task assignment, or project assignment should start an agent session, and assembles the prompt context … |
| [`agent_trigger/core`](agent_trigger/core/AGENTS.md) (package `agent_trigger_core`) | Part of `agent_trigger`: the domain: models, ports and services. No I/O. |
| [`agent_trigger/outbound`](agent_trigger/outbound/AGENTS.md) (package `agent_trigger_outbound`) | Part of `agent_trigger`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`bots`](bots/AGENTS.md) | Part of agent sessions: owns the bot entity itself — models, persistence, ownership (user or team), and HTTP/AI-tool adapters, plus lifecycle events for bot mutations … |
| [`bots/core`](bots/core/AGENTS.md) (package `bots_core`) | Part of `bots`: the domain: models, ports and services. No I/O. |
| [`bots/inbound`](bots/inbound/AGENTS.md) (package `bots_inbound`) | Part of `bots`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`bots/outbound`](bots/outbound/AGENTS.md) (package `bots_outbound`) | Part of `bots`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`brain_gateway`](brain_gateway/AGENTS.md) | Part of agent teammates: the harness routes a teammate's brain (Pi, in `@macro-inc/teammate`) calls for providers other than Anthropic, on Macro credits: `/brain/openai/v1/responses` and … |
| [`brain_gateway/core`](brain_gateway/core/AGENTS.md) (package `brain_gateway_core`) | Part of `brain_gateway`: the domain: models, ports and services. No I/O. |
| [`brain_gateway/inbound`](brain_gateway/inbound/AGENTS.md) (package `brain_gateway_inbound`) | Part of `brain_gateway`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`brain_gateway/outbound`](brain_gateway/outbound/AGENTS.md) (package `brain_gateway_outbound`) | Part of `brain_gateway`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`computer_screen`](computer_screen/AGENTS.md) | Computer screen frame and live-view storage for agent sessions. |
| [`computer_screen/core`](computer_screen/core/AGENTS.md) (package `computer_screen_core`) | Part of `computer_screen`: the domain: models, ports and services. No I/O. |
| [`computer_screen/outbound`](computer_screen/outbound/AGENTS.md) (package `computer_screen_outbound`) | Part of `computer_screen`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `claude_fold` |  |
| [`code_execution`](code_execution/AGENTS.md) | Bounded JavaScript execution contracts and Deno runner for agent code mode. |
| [`code_execution/core`](code_execution/core/AGENTS.md) (package `code_execution_core`) | Part of agent code mode: the domain half of bounded JavaScript execution. |
| [`code_execution/outbound`](code_execution/outbound/AGENTS.md) (package `code_execution_outbound`) |  |
| [`code_mode_assets`](code_mode_assets/AGENTS.md) | Agent code mode's generated assets: the public SDK and Handlebars bundled for Deno, the agent SDK documentation catalog, the SDK operation catalog (label, method, path … |
| [`codex_cloud_agents`](codex_cloud_agents/AGENTS.md) | Part of agent sessions: Codex cloud transport and ACP conversations — OAuth/credentials, the OpenAI cloud-task HTTP client, and the ACP adapter used by both the … |
| [`codex_cloud_agents/core`](codex_cloud_agents/core/AGENTS.md) (package `codex_cloud_agents_core`) | Part of `codex_cloud_agents`: the domain: models, ports and services. No I/O. |
| [`codex_cloud_agents/inbound`](codex_cloud_agents/inbound/AGENTS.md) (package `codex_cloud_agents_inbound`) | Part of `codex_cloud_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`codex_cloud_agents/outbound`](codex_cloud_agents/outbound/AGENTS.md) (package `codex_cloud_agents_outbound`) | Part of `codex_cloud_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`codex_connection`](codex_connection/AGENTS.md) | Part of agent sessions: owner-bound Codex OAuth connections — durable device login and encrypted credential storage/rotation for hosted Codex sessions. |
| [`codex_connection/core`](codex_connection/core/AGENTS.md) (package `codex_connection_core`) | Part of `codex_connection`: the domain: models, ports and services. No I/O. |
| [`codex_connection/outbound`](codex_connection/outbound/AGENTS.md) (package `codex_connection_outbound`) | Part of `codex_connection`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `codex_fold` |  |
| [`cursor_api_key`](cursor_api_key/AGENTS.md) | Part of agent sessions: a user's Cursor API key — KMS encryption (`cipher`) and row storage (`store`) for the per-user secret `@cursor` sessions run on. |
| [`cursor_cloud_agents`](cursor_cloud_agents/AGENTS.md) | Part of agent sessions: an ACP agent backed by Cursor cloud agents — one ACP session is one Cursor *agent*, one `session/prompt` is one Cursor *run*, and the run's SSE … |
| [`cursor_cloud_agents/core`](cursor_cloud_agents/core/AGENTS.md) (package `cursor_cloud_agents_core`) | Part of `cursor_cloud_agents`: the domain: models, ports and services. No I/O. |
| [`cursor_cloud_agents/inbound`](cursor_cloud_agents/inbound/AGENTS.md) (package `cursor_cloud_agents_inbound`) | Part of `cursor_cloud_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`cursor_cloud_agents/outbound`](cursor_cloud_agents/outbound/AGENTS.md) (package `cursor_cloud_agents_outbound`) | Part of `cursor_cloud_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`dynamic_ui`](dynamic_ui/AGENTS.md) | The view an agent shows a person (`execution.views.present` in agent sessions, `DisplayResults` in chat), as the web's dynamic-UI renderer draws it. |
| [`harnessd`](harnessd/AGENTS.md) | The agent sign-in daemon baked into the Macro computer image (computers). |
| [`harnessd_protocol`](harnessd_protocol/AGENTS.md) | The wire types of `harnessd`, the agent sign-in daemon on a Macro computer: JSON lines the control plane writes to `harnessd` over `Fleet::exec`, and the lines it … |
| [`harnesses`](harnesses/AGENTS.md) | Belongs to agent sessions: registration for user-run agent harnesses (macrod), called machines in the product. |
| [`harnesses/core`](harnesses/core/AGENTS.md) (package `harnesses_core`) | Part of `harnesses`: the domain: models, ports and services. No I/O. |
| [`harnesses/inbound`](harnesses/inbound/AGENTS.md) (package `harnesses_inbound`) | Part of `harnesses`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`harnesses/outbound`](harnesses/outbound/AGENTS.md) (package `harnesses_outbound`) | Part of `harnesses`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`hosted_runtimes`](hosted_runtimes/AGENTS.md) | Macro computers: hosted VMs a team buys, each running macrod so it shows up in Settings → Runtimes like a paired machine. |
| [`hosted_runtimes/core`](hosted_runtimes/core/AGENTS.md) (package `hosted_runtimes_core`) | Part of `hosted_runtimes`: the domain: models, ports and services. No I/O. |
| [`hosted_runtimes/inbound`](hosted_runtimes/inbound/AGENTS.md) (package `hosted_runtimes_inbound`) | Part of `hosted_runtimes`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`hosted_runtimes/outbound`](hosted_runtimes/outbound/AGENTS.md) (package `hosted_runtimes_outbound`) | Part of `hosted_runtimes`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`macrod`](macrod/AGENTS.md) (package `macrod`) | Part of agent sessions: `macrod`, the agent harness daemon operators run on their own machine — serves a registered harness's agent sessions, bridges the local ACP … |
| [`routine_program`](routine_program/AGENTS.md) | Routines: the typed program a routine runs. |
| [`routines`](routines/AGENTS.md) | Part of the agent sessions feature. |
| [`routines/core`](routines/core/AGENTS.md) (package `routines_core`) | Part of `routines`: the domain: models, ports and services. No I/O. |
| [`routines/inbound`](routines/inbound/AGENTS.md) (package `routines_inbound`) | Part of `routines`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`routines/outbound`](routines/outbound/AGENTS.md) (package `routines_outbound`) | Part of `routines`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`scheduled_action`](scheduled_action/AGENTS.md) | Serves agent sessions' automations ("routines"): the reusable domain and adapters for scheduled and event-triggered agent automations — cron-style schedules plus … |
| [`scheduled_action/core`](scheduled_action/core/AGENTS.md) (package `scheduled_action_core`) | Part of `scheduled_action`: the domain: models, ports and services. No I/O. |
| [`scheduled_action/inbound`](scheduled_action/inbound/AGENTS.md) (package `scheduled_action_inbound`) | Part of `scheduled_action`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`scheduled_action/outbound`](scheduled_action/outbound/AGENTS.md) (package `scheduled_action_outbound`) | Part of `scheduled_action`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`skills`](skills/AGENTS.md) | Part of the agent sessions feature. |
| [`skills/core`](skills/core/AGENTS.md) (package `skills_core`) | Part of `skills`: the domain: models, ports and services. No I/O. |
| [`skills/inbound`](skills/inbound/AGENTS.md) (package `skills_inbound`) | Part of `skills`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`skills/outbound`](skills/outbound/AGENTS.md) (package `skills_outbound`) | Part of `skills`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`suggestion_generation`](suggestion_generation/AGENTS.md) | Generations for Suggestions and routine suggestions: runs of hidden agent sessions, at onboarding, in each person's night and when they ask for fresh suggestions, that … |
| [`suggestion_generation/core`](suggestion_generation/core/AGENTS.md) (package `suggestion_generation_core`) | Part of `suggestion_generation`: the domain: models, ports and services. No I/O. |
| [`suggestion_generation/inbound`](suggestion_generation/inbound/AGENTS.md) (package `suggestion_generation_inbound`) | Part of `suggestion_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`suggestion_generation/outbound`](suggestion_generation/outbound/AGENTS.md) (package `suggestion_generation_outbound`) | Part of `suggestion_generation`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`suggestions`](suggestions/AGENTS.md) | Suggestions: each person's feed of proactive suggestions (a prompt to run, a note about specific items, or a routine suggestion), written and managed by hidden … |
| [`suggestions/core`](suggestions/core/AGENTS.md) (package `suggestions_core`) | Part of `suggestions`: the domain: models, ports and services. No I/O. |
| [`suggestions/inbound`](suggestions/inbound/AGENTS.md) (package `suggestions_inbound`) | Part of `suggestions`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`suggestions/outbound`](suggestions/outbound/AGENTS.md) (package `suggestions_outbound`) | Part of `suggestions`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`suggestions_db_utils`](suggestions_db_utils/AGENTS.md) | Transactional helpers for the `suggestion` tables, for writes that commit with another crate's: routine suggestions (`crates/agents/scheduled_action`) keep, dismiss, retire and … |
| [`system_skills`](system_skills/AGENTS.md) | Agent skills: Macro's built-in skills, available to every user. |
| [`team_agents`](team_agents/AGENTS.md) | Agent teammates: AI members of a team, each a real Macro account with its own Macro computer and workspace repository, behind the `enable-agent-teammates` PostHog flag. |
| [`team_agents/core`](team_agents/core/AGENTS.md) (package `team_agents_core`) | Part of `team_agents`: the domain: models, ports and services. No I/O. |
| [`team_agents/inbound`](team_agents/inbound/AGENTS.md) (package `team_agents_inbound`) | Part of `team_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`team_agents/outbound`](team_agents/outbound/AGENTS.md) (package `team_agents_outbound`) | Part of `team_agents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammate_guest_protocol`](teammate_guest_protocol/AGENTS.md) | Part of agent teammates: the typed protocol between the harness and the teammate guest daemon (commands, frames, runtime updates). |
| [`teammate_work_log`](teammate_work_log/AGENTS.md) | Part of agent teammates: what a teammate did, for the Activity tab of its DM. |
| [`teammate_work_log/core`](teammate_work_log/core/AGENTS.md) (package `teammate_work_log_core`) | Part of `teammate_work_log`: the domain: models, ports and services. No I/O. |
| [`teammate_work_log/outbound`](teammate_work_log/outbound/AGENTS.md) (package `teammate_work_log_outbound`) | Part of `teammate_work_log`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammates_control`](teammates_control/AGENTS.md) | Part of agent teammates: the control plane, one typed `AdminCommand` served at `POST /internal/admin` and sent by `teammates_admin`. |
| [`teammates_control/core`](teammates_control/core/) (package `teammates_control_core`) | Part of `teammates_control`: the command, dispatch, audit record, error and the `runtime` area over `hosted_runtimes_core`. No I/O. |
| [`teammates_control/inbound`](teammates_control/inbound/) (package `teammates_control_inbound`) | Part of `teammates_control`: the `POST /internal/admin` route. |
| [`teammates_control/outbound`](teammates_control/outbound/) (package `teammates_control_outbound`) | Part of `teammates_control`: the `teammates_admin_audit` log in MacroDB. |

## Recipes

- Add a crate here: create `crates/agents/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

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

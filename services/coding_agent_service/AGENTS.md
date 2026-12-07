# coding-agent-worker

Bun/Hono service that boots a sandboxed container running a coding agent
(opencode) and relays ACP frames between it and `agent_proxy`, triggered by a
`start_agent_session <repo-url> [prompt...]` chat message. The ACP session and
handshake belong to `agent_proxy`; this worker never speaks ACP itself.

## Gotchas

- `assertSafeRepoUrl` in `src/provision.ts` is the only guard against shell
  injection into the provisioning script; any new step that interpolates
  untrusted strings needs the same care.
- `src/protocol/generated.ts` comes from `crates/ai/sessions/agent_runtime_protocol`'s
  Specta types; never hand-edit it, rerun `just gen-protocol`.
- `src/provision.ts` is coupled to the container image
  (`container/Dockerfile`, `just build-image`), not to a provider. A new
  provider implements `CommandRunner`/`AgentSandbox` from
  `src/interfaces.ts`.

## Checks

- `just typecheck` and `bun test`.

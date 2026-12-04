# muppet

## What it is

The library an agent teammate is built on. An agent is a behavior: event
sources, handlers that decide when to wake the agent, and capabilities the
agent uses by writing type-checked scripts. A behavior is chained
(`behavior().decorate(...).source(...).capability(...).on(...)`) and run on
a runtime; a script that fails type checking never runs.

## Start here

- `DESIGN.md`: the model and the layout an agent's repository follows.
- `STYLE.md`: the library's own style rules.
- `core/behavior.ts`: the behavior builder and `serve`.
- `core/capability.ts`, `core/code.ts`: capabilities and how scripts run.
- `core/maintenance.ts`: the dispatch fence and invocation receipts.
- `utilities/scripts/index.ts`: the script type checker and loader.
- `examples/`: two small agents that run without credentials.

## Scope

- Owns: behavior, event, hook, capability and runtime mechanisms; the Claude
  Code agent; utilities any agent can use (schedules, jobs, credentials,
  browser, Macro chat, failures, telemetry, time, greeting).
- Not here: an agent's prompts, memory or product logic → its own
  repository, started from `../starter-agent` and running `../teammate`.

## Boundaries

- Depends on: `@macro-inc/sdk` (the workspace `packages/sdk`, built to
  `dist/`), the Claude Agent SDK, TypeScript.
- Used by: `../teammate`. Agent images place it at
  `node_modules/@macro-inc/muppet` as TypeScript source, no build.

## Checks

From this directory, after `bun install` at the root and `bun run build` in
`packages/sdk`:

- `bun run typecheck`, `bun test`
- Biome through the root `just check`.

## Gotchas

- `STYLE.md` wins over the web rules: no casts or classes, pure functions
  with every dependency injected, no literal paths; Bun APIs and Temporal on
  purpose.
- The library does no IO and holds no paths: an agent's context provides
  both, and system programs (chromium, ffmpeg) come from the agent's image
  (`nix/macro-box`).
- Temporal comes from `temporal-polyfill` (`utilities/time` or the
  `bunfig.toml` preload); a new entry point using Temporal imports it.
- A capability is a module of typed functions taking the context, then one
  input object. No input or output schemas; zod only for data another
  program produced.
- Credentials come only from `envFileCredentials` (read-only enrollment
  file) and `withheldCredentials`; `sopsCredentials` is deprecated and goes at
  the next major.
- The code-mode tools are `RunCapabilityScript` and `DescribeCapabilities`
  (`agents/code-tools.ts`), never Macro's MCP tool names.
- Overlapping typing in one channel goes through `typingIndicators`
  (`utilities/macro/chat`).
- Agents import this library from source, so changing an exported function
  breaks every agent. The API only grows: `apiLevel` in `package.json` and
  `api.json` record each level's exports (`core/test/api.test.ts`), and a
  removal is never allowed.
- Raise `apiLevel` with any export change, in its own change, before the
  `packages/teammate` change that uses it; `nix/macro-box/_agent-runtime.nix`
  asserts the teammate's `muppetApi` fits its muppet.

## Related

- [Agent teammates design](../../docs/design/agent-teammates.md)
- `packages/teammate/AGENTS.md`, `packages/starter-agent/`

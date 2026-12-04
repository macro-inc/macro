# muppet

The library an agent teammate is built on: a behavior is chained event sources,
handlers that decide when to wake the agent, and capabilities it uses by
writing type-checked scripts (a script that fails the check never runs). Read
`DESIGN.md` (the model and an agent repository's layout) and `STYLE.md`. An
agent's prompts, memory and product logic live in its own repository, started
from `../starter-agent` and running `../teammate`.

## Checks

After `bun install` at the root and `bun run build` in `packages/sdk`:
`bun run typecheck` and `bun test` here; Biome through the root `just check`.

## Gotchas

- `STYLE.md` wins over the web rules: no casts or classes, pure functions with
  every dependency injected, no literal paths; Bun APIs and Temporal on purpose.
- The library does no IO and holds no paths: an agent's context provides both,
  and system programs (chromium, ffmpeg) come from the agent's image.
- Temporal comes from `temporal-polyfill` (`utilities/time` or the
  `bunfig.toml` preload); a new entry point using Temporal imports it.
- A capability is a module of typed functions taking the context, then one
  input object. No input or output schemas; zod only for data another program
  produced.
- Credentials come only from `envFileCredentials` and `withheldCredentials`;
  `sopsCredentials` is deprecated and goes at the next major.
- The code-mode tools are `RunCapabilityScript` and `DescribeCapabilities`,
  never Macro's MCP tool names.
- Overlapping typing in one channel goes through `typingIndicators`.
- Agents import this library from source (no build), so changing an export
  breaks every agent. The API only grows: `apiLevel` in `package.json` and
  `api.json` record each level's exports (`core/test/api.test.ts`); a removal
  is never allowed.
- Raise `apiLevel` with any export change, in its own change, before the
  `packages/teammate` change that uses it; `nix/macro-box/_agent-runtime.nix`
  asserts the teammate's `muppetApi` fits its muppet.

[Agent teammates design](../../docs/design/agent-teammates.md)

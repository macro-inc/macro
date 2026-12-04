# teammate

## What it is

`@macro-inc/teammate`: everything an agent teammate does, as one versioned
package: capabilities, prompts, the charter, guards and the Pi brain. An agent's
own repository, rendered from `../starter-agent`, holds who it is (its
`../starter-agent/AGENT.md`, config, own capabilities and memory) and imports
this package's `cli.ts`.

## Start here

- `ARCHITECTURE.md`: layout and the rules the code keeps (no casts, IO only in
  `behavior/context`, paths only through config).
- `TESTING.md`: writing capabilities and their tests with the `testing/` kit.
- `PROMPTS.md`: every prompt each wake, call and side model gets.
- `behavior/index.ts`: the whole behavior; `index.ts` builds the real context;
  `cli.ts` is the agent's CLI (`commands.ts` for what runs as the agent).
- `eval/`: the brain evaluation (`agent eval`) over stand-in capabilities.

## Boundaries

- Depends on: `@macro-inc/muppet` (`muppetApi` ≤ its `apiLevel`),
  `@macro-inc/sdk`, `@macro-inc/observability`.
- Used by: every agent repository, as TypeScript source the agent's image places
  in `node_modules/@macro-inc/teammate`.

## Checks

From this directory, after the root `bun install` and `bun run build` in
`packages/sdk`:

- `bun run check` (typecheck and tests, scenarios included); `just check` for
  Biome; `bun run scenarios` for the full-wake scenarios alone.
- `../starter-agent`: `bun run check` runs a repository against this package.
- `behavior/agent/pi/test/offline.test.ts` needs `unshare` and `strace`.

## Gotchas

- Prompt wording lives in Markdown files filled by `behavior/prompt/fill.ts`, never
  in TypeScript strings; `behavior/prompt/test/prompts.test.ts` snapshots them
  (`bun test --update-snapshots`).
- Copies held equal by tests: `behavior/prompt/charter/mention-tags.md` with
  `crates/prompt/src/mention_tags.md`, and `behavior/redaction`'s shapes with
  `crates/secret_masking`. Change the crate, then copy.
- A new capability area gets `capabilities/<area>/index.ts` re-exporting
  `behavior/capabilities/<area>` (`test/capability-paths.test.ts`).
- Scripts run under bwrap without credentials: fetch and push go through
  `heartbeat.git`, and the agent's own git only through `agentGit`
  (`behavior/capabilities/heartbeat/repository.ts`), never `git` by hand.
- Read the agent's repository from `config.root`, never beside this package,
  which is read-only on a computer.
- Owner-configurable behaviors (booleans or bounded ints: greeting, typing
  indicator/speed, fixed DM) belong in `behavior/capabilities/settings/registry.ts`
  (`config/behavior.json`, read via `readBehavior`) so the agent can list
  (`mySettings`) and update them (`setMySetting`, which commits `config/behavior.json` alone so migrations never see a dirty brain).
- `capabilities/profile` edits the agent's face (`@macro-inc/agent-portrait`),
  name, role, and voice (`PATCH /team_agents/me`); `change_voice` rejoins an
  active call immediately.
- Code asks for a model role (`behavior/agent/roles.ts`), never a model.
- Read refusals by their typed code (`crates/brain_gateway/contract/refusals.json`),
  never the prose.
- Only the agent's process cancels a job; others forward over the relay
  (`behavior/capabilities/steer/DESIGN.md`).
- Eval stand-ins are type-checked against the real functions
  (`eval/world/mirror.ts`): change them together.
- Raise `version` once per release: it is in the root `bun.lock`, so a bump also
  refreshes `nix-support/node_modules-hashes.json`. Raise `muppetApi` only after
  muppet's `apiLevel`.
- A change to files every existing brain has (standing instructions, config keys,
  state layout) is a brain migration plus the same change in `../starter-agent`
  ([brain migrations](../../docs/design/brain-migrations.md)).
- Third-party packages are locked by this `bun.lock`
  (`tooling/scripts/starter-agent-lock.sh`), which the image installs from.

## Related

- Docs: [agent teammates](../../docs/design/agent-teammates.md),
  `ENGINEERING.md`, `packages/muppet/AGENTS.md`

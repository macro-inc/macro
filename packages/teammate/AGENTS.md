# teammate

## What it is

`@macro-inc/teammate`: everything an agent teammate does, as one versioned
package (`version` in `package.json`, semver). Its capabilities, their prompts,
the charter, the composer, the guards and the Claude brain. An agent's own
repository (rendered from `../starter-agent`) is who it is: `agent.json`,
`AGENT.md` (standing instructions), `config/`, its own `capabilities/`
(loaded by `behavior/context/own.ts`), its memory, and the `teammate`
version it was made for. The repository's `cli.ts` imports this package's.

## Start here

- `ARCHITECTURE.md`: layout and the rules the code keeps (no casts, IO only in
  `behavior/context`, paths only through config).
- `PROMPTS.md`: every prompt each wake, call and side model gets, and the plan.
- `behavior/index.ts`: the whole behavior; `index.ts` builds the real context;
  `cli.ts` is `bin/agent`.

## Prompts

Prompt prose is a `.md` file beside the code that fills it in (`fill` from
`behavior/prompt/fill.ts`: `{{name}}` placeholders; a missing or unused value
throws). The charter is `behavior/prompt/charter.ts`: product sections around
the repository's `AGENT.md`. Change wording in the file, never in a TypeScript
string; `behavior/prompt/test/prompts.test.ts` snapshots every prompt, so a
wording change is reviewed as its snapshot diff (`bun test --update-snapshots`).

## Moving a repository to the thin template

`migrate/thin.ts` turns a repository seeded from an older, fat template
(its own copy of `behavior/`) into the thin one in one "Move to
@macro-inc/teammate" commit, on a clone or the server's bare repository. It
keeps `AGENT.md`'s standing instructions, `agent.json`, `config/`, `state/`,
what the template never had, and own capabilities that would load (moved to
`capabilities/<name>`); it drops what any template version seeded
(`migrate/starter-history.json`) and names each dropped file someone changed
(and an own capability that would not load), which `--apply` refuses to
lose without `--drop-changed`; the commit lists them, and its parent keeps
them. When it drops anything or the charter was edited, it also writes
`state/memory/migration/moved.json`; on its first start after the move the
teammate DMs its owner what was left out and wakes itself
once to hear it (`behavior/capabilities/migration/notice.ts`). Dry run by default (nothing written, not even objects); `--apply`
moves the branch only if it hasn't moved since. For a dev teammate,
`MACRO_DEV_API_KEY=... tooling/scripts/teammate-thin-dry-run.sh <agent user id>`
prints the plan from a read-only clone; a runtime update of kind `migrate`
(`docs/runbooks/firecracker-computers-rollout.md`) applies it on the
computer. When `../starter-agent` changes, run
`bun migrate/starter-history.ts` (its test fails until you do).

## Boundaries

- Depends on: `@macro-inc/muppet` (runtime, `muppetApi` here ≤ its
  `apiLevel`), `@macro-inc/sdk`, `@macro-inc/observability`.
- Used by: every agent repository, through `node_modules/@macro-inc/teammate`,
  placed there by the agent's image (TypeScript source, no build).

## Checks

Run from this directory, after `bun install` at the root and `bun run build`
in `packages/sdk`:

- `bun run check` (typecheck and tests); `just check` for Biome.
- `../starter-agent`: `bun run check` runs the repository against this package.

## Gotchas

- Anything in an agent's repository is read from `config.root` (the
  workspace), never beside this package: the package is read-only on a
  computer. `config/screen.json` is the example: the agent tunes it.
- Raise `version` once per release, not per change: it is in the root
  `bun.lock`, so a bump also refreshes `nix-support/node_modules-hashes.json`.
  Raise `muppetApi` only after muppet's `apiLevel`.
- Its third-party packages are locked by `bun.lock` here
  (`tooling/scripts/starter-agent-lock.sh`), which the image installs from.

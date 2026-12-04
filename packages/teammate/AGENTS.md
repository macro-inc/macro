# teammate

`@macro-inc/teammate`: everything an agent teammate does (capabilities, prompts,
charter, guards, the Pi brain) as one versioned package, read as TypeScript
source from each agent's image. An agent's own repository, rendered from
`../starter-agent`, holds who it is and imports `cli.ts`. Read `ARCHITECTURE.md`
(no casts, IO only in `behavior/context`, paths only through config),
`TESTING.md` and `PROMPTS.md`.

## Checks

After the root `bun install` and `bun run build` in `packages/sdk`:
`bun run check` here and in `../starter-agent` (typecheck, tests, scenarios),
`just check` for Biome. The Pi brain's `offline.test.ts` needs `unshare` and `strace`.

## Gotchas

- Prompt wording lives in Markdown filled by `behavior/prompt/fill.ts`, never in
  TypeScript strings; `behavior/prompt/test/prompts.test.ts` snapshots them.
- Copies held equal by tests: `behavior/prompt/charter/mention-tags.md` with
  `crates/prompt/src/mention_tags.md`, and `behavior/redaction`'s shapes with
  `crates/secret_masking`. Change the crate, then copy.
- A new capability area gets `capabilities/<area>/index.ts` re-exporting
  `behavior/capabilities/<area>` (`test/capability-paths.test.ts`).
- Scripts run under bwrap without credentials: fetch and push go through
  `heartbeat.git`, the agent's own git only through `agentGit`, never by hand.
- Read the agent's repository from `config.root`, never beside this package,
  which is read-only on a computer.
- Owner-configurable behaviors (booleans or bounded ints) belong in
  `behavior/capabilities/settings/registry.ts` (`config/behavior.json`), so the
  agent can list (`mySettings`) and change them (`setMySetting`, which commits
  that file alone so migrations never see a dirty brain).
- The call voice is listed and changed the same way, as the `voice` key
  (`SettingKey` is `BehaviorSettingKey` plus `voice`), but stays in
  `config/voice.json`: `setMySetting({ key: 'voice' })` goes through the
  profile's `setVoice`. Never put it in `BehaviorSettings`. `change_voice`
  rejoins an active call at once.
- Code asks for a model role (`behavior/agent/roles.ts`), never a model.
- Read refusals by their typed code (`crates/brain_gateway/contract/refusals.json`).
- Only the agent's process cancels a job; others forward over the relay.
- A run woken by mail is held by `behavior/agent/guards/mail-wake.ts`; a new
  capability that writes, posts, contacts someone or spends goes in its
  `deniedFunctions`. Only mail the agent expected may finish that sign-up.
- Eval stand-ins are type-checked against the real functions
  (`eval/world/mirror.ts`): change them together.
- Raise `version` once per release: it is in the root `bun.lock`, so a bump also
  refreshes `nix-support/node_modules-hashes.json`. Raise `muppetApi` only after
  muppet's `apiLevel`.
- A change to files every brain has (standing instructions, config keys, state
  layout) is a [brain migration](../../docs/design/brain-migrations.md) plus the
  same change in `../starter-agent`.
- Third-party packages are locked by this `bun.lock`
  (`tooling/scripts/starter-agent-lock.sh`), which the image installs from.

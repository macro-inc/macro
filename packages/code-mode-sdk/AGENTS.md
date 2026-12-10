# Code-mode SDK bundle

Packages the public Macro SDK and Handlebars for restricted Deno execution and
builds the agent documentation catalog; `crates/ai/code_mode/code_mode_assets` runs
`scripts/generate.ts` at build time. TypeDoc rendering belongs to
`packages/sdk-docs`.

## Checks

From this directory, after `bun install --frozen-lockfile` at the root and in
`packages/sdk` (the generator refuses to run without its `node_modules`):

- `bun run type-check`, `bun run test`; root `just check` formats with
  `apps/web/biome.jsonc`.
- `cargo test -p code_execution_core -p code_execution_outbound -- --include-ignored` runs the bundle in Deno.

## Gotchas

- Outputs are never committed. A new generator input goes into
  `GENERATOR_INPUTS` in `crates/ai/code_mode/code_mode_assets/build.rs` and
  `codeModeAssetsSrc` in `nix/cloud-storage.nix`.
- Keep each entity index (`scripts/typedoc.ts`) under 16 KiB with concise TSDoc
  first sentences, preserving the [SDK's operating
  constraints](../sdk/AGENTS.md#gotchas). Lazy accessors keep their signatures;
  a union over 16 KiB (`EditOp`) lists members as `EditOp.<discriminator>`.
  `crmEmailPrivacy` is its own index for the same bound.
- `scripts/catalog.ts`: one topic per entity directory, except tasks, task
  templates and `time`, which share tasks. Jev routes it in parallel
  32-question calls, so its size is uncapped.
- Every entity needs exactly one `@routing` sentence ("Use when …; not …"), and
  every tag must sit inside an entity, or generation fails. `@agent` blocks form
  its guide (`packages/sdk-docs/src/render.ts`).
- The bundle's entry is generated: `src/index.ts` plus `sdkReceivers`, the
  class behind each kind-table receiver (`buildKindTable(...).runtime`),
  which code execution's runtime backstop wraps.
- `sdk-types.json` is what programs type-check against; Handlebars stays out of
  the routine fingerprint. Whole-program `@agent` examples are fenced
  `typescript`, typed with `CodeContext`, and checked by `crates/ai/code_mode/agent_code_mode`.
- Keep `postReads` in `generate.ts` in step with
  `agent_correlation::scope::POST_READS`; harness tests compare them. Policy
  activation stays a sharing write.
- With the verb header on, the bundled SDK adds each call's hand-assigned
  display verb.
- External chat sends and uploads use only the credential owner's connection
  (their session or own API token); bots never send, and pairing and access
  controls need the person's session.

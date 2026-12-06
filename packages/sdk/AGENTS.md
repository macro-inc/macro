# Macro SDK

`@macro-inc/sdk`: entity handles over the generated service clients. Agent code
mode programs run against it, so its TSDoc is agent-facing documentation.
Wrapping an endpoint: the `add-sdk-endpoint` skill and the
[SDK rule](../../.agents/rules/sdk.md). Releases: `RELEASING.md`.

## Boundaries

- Never edit `generated/` or `specs/`. A generated-runtime fix is a patch of the
  `@hey-api/openapi-ts` template in `apps/web/patches/`, then `bun run generate`.
- After an API change, regenerate Rust OpenAPI and web clients first, then
  `bun run sync-specs && bun run generate`. `generated/agent-fold/` comes from
  `cargo run -p agent_fold --bin export_types`.
- `src/calls/` ships only as `/calls/node` and `/calls/browser`; keep it and
  LiveKit out of `src/macro.ts` (`CALLS.md`).
- `../sdk-docs`, `../sdk-mcp` and `crates/code_mode_assets` are generated at
  build time, never committed.
- `CallRecord.sharePermissions()` reads the owner-only saved policy and returns user/channel handles; it does not infer grants from call-record metadata.
- Human-session-only routes stay in the coverage exclusions.

## Checks

- `bun test`, `bun run check`, `bun run coverage`, `bun run lint`; after a
  build, `bun run check:pack`.
- Public API or doc changes: `bun run test` in `../sdk-docs` and
  `../code-mode-sdk`; changed signatures or hint tags:
  `bun run generate && bunx vitest run -u` in `../sdk-mcp`.

## Gotchas

- `Task.addBlockers`/`removeBlockers` and `addDependents`/`removeDependents` send authored handle deltas, never read-and-replace relationship lists; removal needs blocked-task Edit, added blockers need View, and changed dependents need Edit.
- Invoke the generator CLI once instead of passing imported config arrays programmatically; config-file merging otherwise multiplies jobs.
- Export every handle class from `src/macro.ts`, at least as a type, or code
  mode's type check fails programs naming it (`tests/root-exports.test.ts`).
- Code mode shows only signatures and the first doc sentence (160 chars): lead
  with the rule an agent must follow, one `@routing` sentence per namespace,
  area rules in `@agent` blocks, never in `crates/prompt`.
- Programs are untyped JS: create-style methods call `rejectUnknownOptions`;
  auto-paginating iterators use `iterate`.
- Handles serialize identity or loaded detail, never clients or tokens;
  `withListed` seeds only fields meaning the same as detail's.
- Sandboxes reach only Macro hosts: file bytes go through storage and the
  export host, never only a presigned S3 URL.
- Program sends are refused with 403; programs use `*Confirmed` methods.
- Live events: `src/events/subscribe.ts` (resume replays at most 2 minutes).
- Password vault classes are `@mcp-exclude`: secrets never reach model context.
- Carry the draft generation through every draft mutation and send draft
  writes with `X-Email-Link-Id`. Mock SDK mutation tests.
- Root Bun workspace member: a dependency change refreshes
  `nix-support/node_modules-hashes.json`
  (`tooling/scripts/update-node-modules-hash.sh`). Local harness port: 8101.

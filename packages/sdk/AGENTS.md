# Macro SDK

## What it is

The public TypeScript SDK (`@macro-inc/sdk`): entity handles over the generated
service clients. It is also what agent code mode programs run against, so its
TSDoc is agent-facing documentation. Auth and hosts come from `MacroClient`;
permissions stay enforced by the backend APIs.

## Start here

- `src/macro.ts`: public exports and namespace registration.
- `src/entities/entity.ts`: lazy detail reads, mutation invalidation, safe JSON.
- `src/entities/<noun>/`: one handle class plus namespace per entity.
- `src/utils/pagination.ts`, `src/utils/options.ts`: shared iterator and
  option-checking helpers.
- `services.ts`, `openapi-ts.config.ts`: inputs for the generated clients.

## Boundaries

- Handwritten behavior lives in `src/`; never edit `generated/` or `specs/`. A
  fix to the generated runtime (`generated/*/core/`) is a patch of the
  `@hey-api/openapi-ts` template in `apps/web/patches/`, then `bun run generate`.
- `src/calls/` ships only as `@macro-inc/sdk/calls/node` and `/calls/browser`;
  keep it and LiveKit out of `src/macro.ts` (`CALLS.md`).
- `../sdk-docs`, `../sdk-mcp` and `crates/code_mode_assets` are generated from
  this source at build time and never committed.
- Human-session-only routes (Passwords vault UI, WhatsApp pairing, hosted
  computer management, notification bulk settings) stay in the coverage
  exclusions, not the public SDK.

## Recipes

- Wrap an endpoint: the `add-sdk-endpoint` skill and the
  [SDK rule](../../.agents/rules/sdk.md) (handles not ids, hint tags, verbs).
- Regenerate after an API change: regenerate Rust OpenAPI and web clients first,
  then `bun run sync-specs && bun run generate`. On a merge conflict in
  `generated/`, run both on the merged specs before regenerating.
- `generated/agent-fold/` is not OpenAPI:
  `cargo run -p agent_fold --bin export_types`.

## Checks

- From this directory: `bun test`, `bun run check`, `bun run coverage`,
  `bun run lint`; after a build, `bun run check:pack`.
- Public API or doc changes: `bun run test` in `../sdk-docs` and
  `../code-mode-sdk`; changed signatures or hint tags: `bun run generate &&
  bunx vitest run -u` in `../sdk-mcp`.

## Gotchas

- Export every entity handle class from `src/macro.ts`, at least as a type, or
  programs that name it fail the code-mode type check
  (`tests/root-exports.test.ts`).
- Code mode shows agents only each method's signature and first doc sentence
  (160 chars). Open a method's doc with the rule an agent must follow; give each
  topic one `@routing` sentence on its namespace class, and put area rules in
  `@agent` blocks, never in `crates/prompt`.
- Programs are untyped JS: create-style methods call `rejectUnknownOptions`, and
  every auto-paginating iterator uses `iterate` (`maxItems` caps the total and no
  page is fetched after the caller breaks).
- Handles serialize identity or loaded detail, never clients or tokens.
  `withListed` seeds only fields whose listing value means the same as detail's.
- Code-mode sandboxes reach only Macro hosts: file bytes go through storage and
  the export host, never only a presigned S3 URL.
- Program sends (`email.send`, `EmailThread.reply`, `calendar.createEvent`) are
  refused with 403; programs use the `*Confirmed` methods or a session review.
- Password vault classes are `@mcp-exclude`: secrets reach the agent's runtime,
  never model context.
- Carry the draft generation through every draft mutation and send draft writes
  with `X-Email-Link-Id`; a stale generation needs a fresh read and reapproval.
- Writes against hosted data are real actions: mock SDK mutation tests.
- The SDK is a root Bun workspace member (no local `bun.lock`). A dependency
  change refreshes both hashes in `nix-support/node_modules-hashes.json`
  (`tooling/scripts/update-node-modules-hash.sh`).
- Local cognition and routine URLs use the harness host port 8101.

## Related

- `README.md` · `RELEASING.md` · `CALLS.md` · `release-sdk` skill

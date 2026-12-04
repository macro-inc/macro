# SDK MCP tools

## What it is

The tool surface of the MCP server for ChatGPT, generated from the public Macro
SDK (`packages/sdk`): every public SDK method is an operation, grouped into
tools by SDK entity and hint class. Operations run the SDK as the caller, so no
tool is handwritten.

## How it works

- `scripts/generate.ts` reads the SDK with the TypeScript compiler and writes
  the operation catalog to a gitignored `generated` folder: each method, its
  parameter schemas from the TS types, and its hint class from TSDoc tags.
- `src/tools.ts` turns operations into tools: by default
  `<entity>_read` / `_write` / `_delete`, each one `op` discriminated union.
  Both groupings are snapshotted in `src/__snapshots__/`, one line per tool.
- `src/call.ts` validates input with the Zod schemas from `src/validate.ts`,
  mints the handles references name, calls the method and returns its JSON-safe
  result plus the entity's `url`.

## Tags

Every public SDK method carries exactly one of `@readonly`, `@write` (undoable),
`@send` (only sends something new outside Macro; gets its own `<entity>_send`
tool) or `@destructive` (deletes, overwrites, cancels), plus `@openworld` and
`@idempotent` when true. `@mcp-exclude <reason>` leaves a method or class out.
Generation fails on an untagged method, a parameter JSON can't carry, or a class
with methods no operation can reach (add a `static byId` or exclude it).

## Checks

From this directory, after `bun install --frozen-lockfile` at the root and in
`packages/sdk`: `bun run type-check`, `bun run test`. A changed SDK signature or
tag changes the snapshots: review the diff, then `bunx vitest run -u`.

## Gotchas

- URL enrichment stays optional: a failed `webUrl()` lookup never replaces a
  completed operation's result with an error.
- Results serialize handles through `toJSON`; any other class instance is
  reduced to its class name so no authenticated client leaks.
- Handle-only builders (`thread.channel()`), `byId` and `toJSON` are not
  operations; argument-free sub-object calls and readonly sub-object properties
  are paths to that object's operations.
- Groups are code mode's entity directories
  (`packages/code-mode-sdk/scripts/catalog.ts`), renamed or merged by
  `GROUP_NAMES` in the generator; the leftover `core` group should stay empty.
- Write TSDoc for both code mode and these tools: no steering (`preferred`) and
  no comparing Macro with other apps. The generator rewrites `macro.*`
  references and drops `{@link}` markup.

## Related

- Docs: [MCP surfaces](../../docs/architecture/mcp-surfaces.md),
  `packages/sdk/AGENTS.md`

# SDK MCP tools

The ChatGPT MCP server's tool surface, generated from the public SDK: every
public method is an operation run as the caller, so no tool is handwritten.
`scripts/generate.ts` writes the catalog to the gitignored `generated` folder;
`src/tools.ts` groups operations into `<entity>_read` / `_write` / `_delete`
tools with an `op` union (snapshotted in `src/__snapshots__/`); `src/call.ts`
validates with Zod and calls the method. See [MCP
surfaces](../../docs/architecture/mcp-surfaces.md).

## Tags

Every public SDK method carries exactly one of `@readonly`, `@write` (undoable),
`@send` (only sends something new outside Macro; gets its own `<entity>_send`
tool) or `@destructive`, plus `@openworld` and `@idempotent` when true.
`@mcp-exclude <reason>` leaves a method or class out. Generation fails on an
untagged method, a parameter JSON can't carry, or a class no operation can
reach (add a `static byId` or exclude it).

## Checks

From this directory, after `bun install --frozen-lockfile` at the root and in
`packages/sdk`: `bun run type-check`, `bun run test`. A changed SDK signature or
tag changes the snapshots: review the diff, then `bunx vitest run -u`.

## Gotchas

- After SDK method or hint-tag changes, regenerate the catalog, review both tool snapshots and grouped membership expectations, then run the package checks.

- A failed `webUrl()` lookup never replaces a completed operation's result.
- Results serialize handles through `toJSON`; any other class instance becomes
  its class name so no authenticated client leaks.
- Handle-only builders (`thread.channel()`), `byId` and `toJSON` are not
  operations; argument-free sub-object calls and readonly sub-object properties
  are paths to that object's operations.
- Groups are code mode's entity directories (`code-mode-sdk/scripts/catalog.ts`),
  renamed or merged by `GROUP_NAMES`; the leftover `core` group stays empty.
- TSDoc serves code mode and these tools: no steering (`preferred`), no
  comparing Macro with other apps. `macro.*` refs are rewritten, `{@link}` dropped.

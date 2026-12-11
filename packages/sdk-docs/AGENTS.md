# SDK documentation

The public SDK reference and its static documentation worker. `src/render.ts` holds the
shared TypeDoc conversion and Markdown/HTML outputs; `scripts/generate.ts` renders them into
the ignored `dist/docs/`; `README.md` has the local preview commands. SDK behavior and
source comments belong in `../sdk`. Consumers may package canonical Markdown; keep Deno
bundles, tool catalogs and backend artifacts in their own build packages.

## Checks

- `bun run type-check`
- `bun run test` renders fresh build outputs and tests linked public contracts.
- `bun run docs:dev` serves the generated HTML for browser verification.

## Gotchas

- Nothing generated is committed: `dist/docs/{markdown,html}` are build outputs. Edit the
  SDK source; keep links to generated API request/response types.
- `@routing` and `@agent` are agent-only block tags: `renderSdkDocs` returns them as
  `AgentNotes` for `packages/code-mode-sdk` and removes them before writing any output, so
  the public reference never shows them.
- TypeDoc and its Markdown plugin must use the same TypeDoc runtime instance. The workspace
  has other versions; keep the peer resolution in `src/render.ts` and test real generation
  after dependency changes.
- Use TypeDoc's reflection and Markdown plugin for signatures and visibility; don't add a
  separate TypeScript declaration parser.
- Keep `expandObjects` enabled so object alias declarations show concrete fields.
- TypeDoc consumes `@readonly` (the SDK's read hint for agent permissions) and sets the
  readonly flag; `renderSdkDocs` clears that flag on anything not `readonly` in source.
- `@experimental <feature-flag-name>` is configured as a block tag (removed from TypeDoc's
  default `modifierTags`); `renderSdkDocs` validates its flag key syntax and formats the
  experimental warning for both the public reference and `packages/code-mode-sdk`.

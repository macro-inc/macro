# lexical-core

## What it is

Shared Lexical nodes and Markdown conversion for web editors, message renderers
and backend document transformations. Paths below are relative to this package.

## Start here

- `transformers/index.ts`: internal, external and combined import/export sets.
- `utils/auto-link.ts` + `transformers/auto-link.ts`: shared URL matching and
  its adapter to Lexical's inline importer.
- `utils/link-url.ts`: `isAllowedLinkUrl`.
- `transformers/tables.ts`: table cell transformer sets.
- `notion/links.ts`: Notion page, view and database references.
- [README.md](README.md): persisted links, explicit unlinks, canvas text.

## Boundaries

- Runtime code stays independent of the web app and browser-only modules. The
  web composer imports the URL matcher from here; never duplicate it.

## Checks

- From `apps/web`: `bun run test --project lexical-core`.
- From this directory: `bunx @biomejs/biome ci <changed-files>` (include
  untracked files before the first commit).
- Link changes also run `bun run test --project core linksPlugin.test.ts
  StaticMarkdown.test.tsx` in `apps/web`, plus the browser check in
  `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`.

## Gotchas

- Check every saved URL with `isAllowedLinkUrl` before it becomes a link node,
  anchor or open call. Build sets from `STANDARD_TRANSFORMERS`, never Lexical's
  `TRANSFORMERS` (its `LINK` keeps any URL).
- Protect URLs from inline formatting during import, not on rendered text; keep
  unlink state through both Markdown and Lexical JSON saves (see README).
- Collaboration applies edits through `updateFromJSON`: restore editable
  serialized fields there and keep viewer-resolved label caches local, or
  clients overwrite each other's labels.
- Mention Markdown: a user mention needs only `userId`, a document mention only
  `documentId` (`documentName` is a cached label). `parseDateMentionBody`
  (`nodes/DateMentionNode.ts`) accepts JSON or a bare ISO date.
- GitHub bodies go through `normalizeGithubMarkdown` (`utils/github-markdown.ts`)
  first. `DetailsNode` is registered only for read-only renderers, so editors
  and services keep `<details>` as text.
- Table cell sets must keep chip entries matching the paragraph sets (export in
  `EXTERNAL_TRANSFORMERS` order), or tables drop chips.
- `NodeReplacements` must copy `ListNode` start when wrapping as `TaskListNode`,
  or typed numbering resets to 1.
- Images under list items export through `listItemImage`; add it to any new set
  with image transformers. Indented pipe tables import as top-level tables that
  end the list (Lexical has no tables in list items).
- `PROMPT_LANGUAGE` (`prompt`) code blocks are hidden from generic language
  menus; editors that opt in offer it themselves.
- Notion database occurrences are counted per container across recursive
  imports, ignoring code, comments and escaped tags; both parsers read
  `crates/import_notion/fixtures/database_occurrences.md`. Keep malformed and
  external URLs, code and unmapped anchors intact.
- Creation-time snapshots write explicit root pins as `pending:<definitionId>`;
  omit initial pins to keep the blank golden snapshot.

## Related

- [README.md](README.md) · `crates/import_notion/`

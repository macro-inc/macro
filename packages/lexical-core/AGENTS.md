# lexical-core

Shared Lexical nodes and Markdown conversion for web editors, message renderers
and backend document transformations. Runtime code stays independent of the web
app and browser-only modules. [README](README.md) covers persisted links,
explicit unlinks and canvas text.

## Checks

- In `apps/web`: `bun run test --project lexical-core`.
- Here: `bunx @biomejs/biome ci <changed-files>` (include untracked files).
- Link changes: also `bun run test --project core linksPlugin.test.ts
  StaticMarkdown.test.tsx` in `apps/web`, plus the browser check in
  `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/`.

## Gotchas

- Check every saved URL with `isAllowedLinkUrl` before it becomes a link node,
  anchor or open call. Build sets from `STANDARD_TRANSFORMERS`, never Lexical's
  `TRANSFORMERS` (its `LINK` keeps any URL). The web composer imports the URL
  matcher (`utils/auto-link.ts`) from here; never duplicate it.
- Protect URLs from inline formatting during import, not on rendered text; keep
  unlink state through both Markdown and Lexical JSON saves.
- Collaboration applies edits through `updateFromJSON`: restore editable
  serialized fields there and keep viewer-resolved label caches local, or
  clients overwrite each other's labels.
- A user mention needs only `userId`, a document mention only `documentId`
  (`documentName` is a cached label); `parseDateMentionBody` accepts JSON or a
  bare ISO date.
- GitHub bodies go through `normalizeGithubMarkdown` first. `DetailsNode` is
  registered only for read-only renderers; editors keep `<details>` as text.
- Table cell sets keep chip entries matching the paragraph sets (export in
  `EXTERNAL_TRANSFORMERS` order), or tables drop chips.
- `NodeReplacements` copies `ListNode` start when wrapping as `TaskListNode`, or
  typed numbering resets to 1.
- Images under list items export through `listItemImage`; add it to any new set
  with image transformers. Indented pipe tables import as top-level tables that
  end the list.
- `PROMPT_LANGUAGE` (`prompt`) code blocks are hidden from generic language
  menus; editors that opt in offer it themselves.
- Notion database occurrences are counted per container across recursive
  imports, ignoring code, comments and escaped tags; both parsers read
  `crates/import_notion/fixtures/database_occurrences.md`. Keep malformed and
  external URLs, code and unmapped anchors intact.
- Text colors are palette names in TextNode `style` (`utils/text-color.ts`);
  readers draw only those names. `TEXT_COLOR_TRANSFORMERS` sit before
  `CUSTOM_TRANSFORMERS` in the internal sets (Lexical exports through the first
  text-match transformer that answers); external Markdown omits them.
- Creation-time snapshots write explicit root pins as `pending:<definitionId>`;
  omit initial pins to keep the blank golden snapshot.

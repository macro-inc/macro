# Lexical core

## What it is

Shared Lexical nodes and Markdown conversion for web editors, message renderers,
and backend document transformations.

## Start here

- `transformers/index.ts`: internal, external, and combined import/export sets.
- `utils/auto-link.ts` and `transformers/auto-link.ts`: shared URL matching and
  its adapter to Lexical's inline importer.
- `README.md`: persisted link and explicit-unlink behavior.

## Boundaries

Keep runtime code independent of the web app and browser-only modules. The web
composer imports the URL matcher from this package; do not duplicate it.

## Checks

- From `apps/web`: `bun run test --project lexical-core`.
- Run `bunx @biomejs/biome ci <changed-files>` from this directory for its
  format/lint rules; include untracked files before the first commit.
- Link changes also run `bun run test --project core linksPlugin.test.ts
  StaticMarkdown.test.tsx` in `apps/web`, and the browser check documented in
  `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`.

## Gotchas

GitHub comment and PR bodies go through `normalizeGithubMarkdown`
(`utils/github-markdown.ts`) before import: it rewrites GitHub's raw HTML into
Markdown and keeps `<details>` for `transformers/details.ts`. `DetailsNode` is
registered only in `StaticRenderNodeTypes` (read-only renderers); the details
transformer is in every set but does nothing in an editor without the node, so
editors and services keep `<details>` as text.

Human user mention Markdown requires only a nonempty string `userId`; the importer
derives a missing email from `macro|` IDs so web name lookup and clipboard round
trips can resolve the user. Other identities still need an email or display name.
Document mention Markdown requires only `documentId` (cards also need
`blockName`); `documentName` is a cached label the chip replaces with the live
name, and agents routinely omit it. A date mention body is the JSON object or,
as models sometimes write it, a bare ISO date or timestamp;
`parseDateMentionBody` in `nodes/DateMentionNode.ts` reads both.

Collaboration applies in-place edits through `updateFromJSON`. Restore the
node's editable serialized fields there and keep viewer-resolved label caches
local, since clients with different access or cached data can otherwise keep
replacing one another's values.

Keep URLs protected from inline formatting during import; matching rendered
text is too late. Preserve code, mention payloads, existing links, and escaped
literal URLs; escapes of `*`, `_`, `` ` `` and `~` alone don't make a URL
literal, because Lexical's export adds them to unlinked URL text (see
`README.md`). Keep unlink state through both Markdown and Lexical JSON saves.
`NodeReplacements` must copy `ListNode` start when wrapping as `TaskListNode`;
dropping it resets every typed `6.` marker to `1.`

A link's URL comes from saved content: check it with `isAllowedLinkUrl`
(`utils/link-url.ts`) before it becomes a link node, an anchor, or a call to
open it. Build transformer sets from `STANDARD_TRANSFORMERS`, never Lexical's
`TRANSFORMERS` (its `LINK` keeps any URL; see `README.md`).

Table cells import and export through their own transformer sets in
`transformers/tables.ts`. Keep their chip entries matching the paragraph sets
(`EXTERNAL_TRANSFORMERS` order for export), or a table drops chips a paragraph
keeps.

`PROMPT_LANGUAGE` (`prompt`) marks a code block as a prompt block. It is
hidden from generic language menus (`show: false`); the web editors that opt
in offer it themselves, and email shows the fence as code.

An image under a list item is a child of that `ListItemNode`. Lexical runs
element transformers only on top-level nodes, so `listItemImage` exports it as
an indented line, and the image importers attach an indented image line after a
list to its last item. Add it to any new transformer set that has image
transformers.

A pipe table indented under a list item imports as a top-level table after
that item (`E_TABLE_NODE` and `isolatePipeTables` accept indented rows): it
ends the list, and the items after it start a new list whose `start` keeps
the numbering. Lexical has no tables inside list items.

Notion database blocks resolve through `NotionLinks.databases`, a page-local
array keyed by dashless container ID from the URL path and zero-based ordinal
per container. Each target selects a database/table/optional view for the
existing `DocumentCardNode`; absent or failed targets remain named Notion links
with a typed reason. Database mentions remain compact references. Keep the
ordinal counter shared across recursive container imports and ignore code.
Both parsers read `crates/integrations/import_notion/outbound/fixtures/database_occurrences.md`;
split mid-line database tags into blocks, accept self-closing tags and either
quote form, and exclude comments, code and escaped tags from the counter.

Creation-time markdown snapshots write explicit root pins as `pending:<definitionId>`; omit initial pins to preserve the blank golden snapshot and implicit defaults.

The Notion importer parses exact page and view references in `notion/links.ts`.
Keep malformed and external URLs, code, and unmapped block anchors intact.
Recognize an exact child-page block anchor only on a typed child-page placeholder.
Use the child's Notion page URL when the placeholder has no mapped mention so
the deferred workspace import pass can resolve it.
Database cards remain a separate occurrence-based conversion.

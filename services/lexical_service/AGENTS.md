# lexical-service

Bun server exposing stateless Lexical document conversions (plaintext,
search and cognition text, markdown, HTML, XML, snapshots) over an internal
HTTP API, behind the gateway at `/lexical`. Lexical node and editor
primitives belong to `packages/lexical-core`: write a utility there first,
then bind it to a route here. Persistence and CRDT sync belong to
`sync-service`.

## Gotchas

- Called only internally, authenticated by `x-internal-auth-key`
  (`INTERNAL_AUTH_KEY`); it calls `sync-service` with
  `SYNC_SERVICE_AUTH_KEY`. On ECS these come from Doppler and Secrets
  Manager; locally from `docker/docker-compose.yml`.
- Run the bundle, not `src/server.ts` directly: unbundled, Bun hits a TDZ in
  the circular `@lexical/*` imports (see the Dockerfile). Bundling breaks
  dependencies that load files relative to their own module (`css-tree`), so
  import narrow entry points such as `@macro-inc/email-renderer/signature`.
- Logs carry `version`; monitoring's `log-pipelines.ts` files stderr as errors.
- The comment-grant gate (`comment-only-change`) fails closed and needs
  `LEXICAL_SERVICE_AUTH_KEY` set before deploy.
- Deploys to dev on every push to `main` and to prod on release; never deploy
  without explicit permission.
- `POST /snapshot/notion` takes optional `links.databases` occurrences
  `{containerId, ordinal, target}`; `target` is
  `{databaseId, tableId, viewId?}` or `{reason}` (`noAccess`, `notFound`,
  `notImported`, `unresolved`). Container ids are dashless lowercase ids from
  the URL path; ordinals count that container's placements in page-body
  order. Resolved placements become database cards, failed ones keep named
  Notion links, and old callers may omit the array.
- `POST /snapshot/notion-links` inventories exact Notion references in link
  and autolink nodes and can prepare an href-only Loro update for
  destinations the importer verified. Keep code, unmapped block anchors and
  unresolved references out of the update.
## Text masking (`/text/*`)

- `/text/mask` and `/text/unmask` (`src/lib/text-mask`) are stateless: keys
  are content hashes, so unmask masks the original again with the same
  `maxPartChars`. Bump the translation `PREPARATION_VERSION` on rule changes.
- Email HTML: linkedom never moves nodes out of tables. Keys are empty
  `<zqxxxx></zqxxxx>` elements until serialized (a parser reads `<ZQXXXX/>`
  as an open tag); originals go back after serializing, never re-parsed.

## Checks

- From this directory: `bun test --preload ./src/polyfills/prism.ts` (the
  headless Prism global must load before tests import Lexical grammars).
- `bun run plaintext|search|cognition <document-id>` against a local stack
  checks an endpoint end to end.

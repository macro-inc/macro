# apps/web

SolidJS web frontend and Tauri native wrapper (macOS CEF, Linux/Windows wry,
iOS, Android). Path-scoped conventions live in `.agents/rules/web/`; subsystem
and feature gotchas belong in their own subdirectory `AGENTS.md` files — never
append PR notes, bug logs, or feature narration here.

## Commands

Run from `apps/web` unless noted (`bun` is the package manager and runner):

- **Dev server (against deployed dev backend):** `PORT=3003 bun run dev` (pick
  an unused port in 3000–3009; check `lsof -nP -iTCP:<port> -sTCP:LISTEN -t`
  and never kill another session's server). Trust `infra/local/certs/ca.pem`
  (`infra/local/certs/README.md`) or use `MACRO_DEV_HTTPS=false` behind
  Tailscale Serve. Dev data is real; `.cursor/*.sh` / `run-app` are Cursor Cloud
  only.
- **Local backend:** `nix develop --command just run_local --instance <name>`
  from repo root ([running locally](../../docs/development/running-locally.md)).
- **Checks & lint:** `bun run check` (catalogs, cache contracts, tsc, Biome),
  `bun run lint`, `bun run format`, `bun run knip`, `bun run check-entity-icons`.
  From repo root: `just check` (runs type-aware `oxlint` for FE-13
  `no-floating-promises` via `fireAndForget`, ast-grep, and `checks/`).
- **Unit tests:** `bun run test [path]` (15 s project timeout; `vmForks` makes
  `window`/`location` non-configurable — only incompatible tests go in
  `APP_DEFAULT_POOL` in `vitest.config.ts`). Delete `.cache/vitest-modules` on
  stale `Cannot find module` after renames; `await import(...)` heavy lazy
  modules at file top so collection pays cold-cache load.
- **Browser suites (repo root):** `just test-functional` (built bundle),
  `just test-email-rendering`, `just email-e2e-browser`,
  `just test-channels-e2e <instance>`, `just test-database-browser`.
  Run `just test-calendar-details-browser` from `apps/web`. Feature suites:
  `src/features/<name>/browser-test/playwright.config.ts`.
- **Nix hashes:** Refresh `nix-support/node_modules-hashes.json` (Linux and
  Darwin) when manifests, `bun.lock`, or patches change.

## Map

| Path | Contents |
| --- | --- |
| `src/features/` | Product features (`core/`, `primitives/`, `components/`, `views/`, `queries/`). Reference: `entity`, `channel`, `block-md`, `next-soup`. Avoid copying legacy `block-channel`, `block-pdf`. |
| `src/components/` | Shared primitives (`ui/`), shells (`view-shell/`), split/mobile shell (`app/`). |
| `src/routes/` | Route table and agent-open route declarations (`src/routes/AGENTS.md`). |
| `src/lib/` | Queries (`queries/`), service clients (`service-clients/`), auth (`core/auth/`), GraphQL cache (`graphql-cache/`), native IPC (`tauri/`). |
| `tauri/` | Tauri core (`src-tauri/`), macOS CEF (`desktop-cef/`), native plugins (`tauri/AGENTS.md`). |
| `docs/` | Deep guides (`ios-releases.md`, `ios-webkit-gotchas.md`, `playwright-debugging.md`, `graphql-normalized-cache-plan.md`). |

## Cross-cutting gotchas

- **Browser floor & service workers:** `browserslist` in `package.json` pins
  Safari/iOS 16.4 (`ts-/tsx-browser-floor-apis`). Keep `public/sw.js` as a
  retirement endpoint; never register a service worker.
- **iOS / WKWebView:** Keep Web Workers lazy (module-scope `new Worker`
  deadlocks `tauri://`), cancel both `pointerdown` and `mousedown` on editor
  overlays, keep `<input type="file">` attached until `change`/`cancel`, and
  isolate `ReadableStream` callbacks from closing over the stream or `Response`.
  See [`docs/ios-webkit-gotchas.md`](docs/ios-webkit-gotchas.md).
- **Whole-page restyle cost:** Build fails on root-walk CSS selectors
  (`scripts/costly-selectors.ts`): set `::selection` on its color owner and put
  an ancestor class outside `:where()` for `… *` rules (`[&_*]:`, never `**:`).
- **Identity, URLs & entities:** Display/copy user emails via
  `getShownEmail`/`getShownEmailFor` (`@core/user`), never
  `macroIdToEmail`/`idToEmail` (agent teammates use `.invalid`). Open external
  links only via `openExternalUrl`/`isAllowedLinkUrl`. Task projects are
  `initiative`/`INITIATIVE`; `project`/`PROJECT` is legacy Drive folders.
  Composer and universal input tasks go through `createTask`
  (`src/lib/queries/task-create.ts`): its client UUIDv7 makes a resend
  idempotent, so resend only unchanged input.
- **Imperative dialogs & verification:** Wrap imperative dialogs in their own
  `<Suspense>`. Exercise UI changes in a real browser — typecheck, Biome, and
  Vitest miss interaction bugs ([`docs/playwright-debugging.md`](docs/playwright-debugging.md)).
- **IMAP connect:** keep credentials in the capture-excluded form and clear them
  after each attempt; use the server's effective folder roles in settings
  ([web enrollment](../../docs/architecture/imap-engine.md#web-enrollment)).

## Related

- Architecture: [`docs/architecture/frontend-features.md`](../../docs/architecture/frontend-features.md)
  · [`docs/agent-guide/README.md`](../../docs/agent-guide/README.md) ·
  [`docs/ios-releases.md`](docs/ios-releases.md)
- Skills: `writing-typescript-unit-tests`, `feature-flags`, `instrumentation`,
  `add-tour`, `update-translations`, `local-preview`.

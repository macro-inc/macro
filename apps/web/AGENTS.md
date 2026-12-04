# apps/web

SolidJS web frontend and Tauri native wrapper (macOS CEF, Linux/Windows wry,
iOS, Android). Path-scoped conventions live in `.agents/rules/web/` and load
automatically when touching matching files; feature details belong in each
feature's own `AGENTS.md` — do not append feature or PR notes here.

## Commands

Run from `apps/web` unless noted (`bun` is the package manager and runner):

- **Dev server (against deployed dev backend — no local stack needed):**
  `PORT=3003 bun run dev` (pick an unused port in 3000–3009; check ownership
  with `lsof -nP -iTCP:<port> -sTCP:LISTEN -t` and never kill another session's
  server). Trust `infra/local/certs/ca.pem` (`infra/local/certs/README.md`) or
  use Tailscale Serve (`MACRO_DEV_HTTPS=false` for HTTP). Dev data is real;
  `.cursor/*.sh` and `run-app` are Cursor Cloud only.
- **Local backend (when changing Rust/endpoints):**
  `nix develop --command just run_local --instance <name>` from repo root
  ([running locally](../../docs/development/running-locally.md)).
- **Typecheck & lint:** `bun run check` (catalogs, cache contracts, tsc, Biome),
  `bun run lint`, `bun run format`, `bun run knip`, `bun run check-entity-icons`.
  From repo root: `just check` (includes type-aware `oxlint` — FE-13
  `no-floating-promises` with `fireAndForget`, never `void` — plus ast-grep and
  `checks/`; plain `oxlint` without `--type-aware` skips FE-13).
- **Unit tests:** `bun run test [path]` (15 s timeout per project). Runs on
  `vmForks` (`window`/`location` are non-configurable; only incompatible tests
  go on `APP_DEFAULT_POOL` in `vitest.config.ts`). Delete `.cache/vitest-modules`
  if renamed files hit stale `Cannot find module` errors. Import heavy lazy
  modules at file top (`await import(...)`) so collection, not the test timer,
  pays cold-cache load.
- **Browser & specialized suites (from repo root):** `just test-functional`
  (built bundle, not dev server), `just test-email-rendering`,
  `just email-e2e-browser`, `just test-channels-e2e <instance>`,
  `just test-calendar-details-browser`, `just test-database-browser`.
  Feature browser suites live at `src/features/<name>/browser-test/playwright.config.ts`.
- **Native cache plugin tests (Linux, from repo root):**
  `nix develop .#tauri-linux --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p graphql_cache_plugin`.
- **Generated contracts & Nix hashes:** `bun run gen-cache-people-schema --rust`
  for `CacheHost.people`; refresh `nix-support/node_modules-hashes.json` (Linux
  and Darwin) when manifests, `bun.lock`, or patches change.

## Map

| Path | Contents |
| --- | --- |
| `src/features/` | Product features (`core/`, `primitives/`, `components/`, `views/`, `queries/`). Good references: `entity`, `channel`, `block-md`, `next-soup`. Avoid copying legacy `block-channel`, `block-pdf`. |
| `src/components/ui/` | Shared UI primitives (`.agents/rules/web/ui-primitives.md`). |
| `src/components/view-shell/` | Shared desktop/mobile shells, sidebars, `ListHeader`, `ListHeaderSearch`. |
| `src/components/app/` | Split/tab layout, mobile dock/chrome, hotkeys, item drag sensor. |
| `src/lib/queries/` | Shared TanStack Query & Soup GraphQL queries/mutations. |
| `src/lib/service-clients/` | Generated and typed HTTP/WS service clients (no direct calls outside queries). |
| `src/lib/graphql-cache/` | Browser worker / native Tauri cache host, generation fencing, mutation queue. |
| `src/lib/tauri/` | Native IPC bridges, OTA reload holds, zoom, deep-link callbacks. |
| `tauri/src-tauri/` | Shared Rust Tauri core (iOS, Android, Linux, Windows, macOS backend). |
| `tauri/desktop-cef/` | Shipped macOS Chromium (CEF) wrapper (`tauri/desktop-cef/AGENTS.md`). |
| `docs/` | Deep guides (`ios-releases.md`, `ios-webkit-gotchas.md`, `playwright-debugging.md`, `graphql-normalized-cache-plan.md`). |

## Cross-cutting gotchas

- **Browser floor & service workers:** `browserslist` in `package.json` sets the
  Safari/iOS 16.4 floor (enforced by `ts-/tsx-browser-floor-apis`). The app does
  not register a service worker; keep `public/sw.js` as a retirement endpoint.
- **iOS / WKWebView:** Web Workers must be lazy (module-scope `new Worker`
  deadlocks `tauri://`), editor overlays must cancel both `pointerdown` and
  `mousedown`, keep `<input type="file">` attached until `change`/`cancel`, and
  isolate `ReadableStream` callbacks from closing over the stream or `Response`.
  Full rules and diagnostic runbooks: [`docs/ios-webkit-gotchas.md`](docs/ios-webkit-gotchas.md).
- **Native OTA & desktop builds:** Keep `native-commands.json` aligned with
  Tauri handlers (raise `min-native-build.json` or handle `Command … not found`
  for older binaries). Register new `src/lib/core/build-*-wasm` packages in
  `nix/tauri-desktop.nix` `coreWasmPackages`. Route video imports through
  `webHostedUrl` (`dist/web-hosted/` is stripped from native bundles;
  `scripts/web-hosted.test.ts`). Keep `dragDropEnabled: false` in wry macOS/Windows
  configs (`desktop-cef` enables it); keep desktop-only Tauri permissions in
  `capabilities/desktop.json`, not `default.json` (which trips mobile native gates).
- **Reload holds & auth/session lifecycle:** Hold OTA auto-reloads with
  `holdAutomaticReload` / `createAutomaticReloadHold` across unsaved drafts and
  native auth sheets. Write `syncLoginStorage(true)` before hosted SSO redirects
  and on native code redemption (cookies are HttpOnly/native-jar). On confirmed
  401, disable cache sessions and clear login hints; `signOutDevice` suspends
  refreshes and closes Soup sockets before `POST /logout`.
- **GraphQL cache & generation fencing:** Capture the owner generation before
  HTTP or subscription dispatch and pass it through every content write
  (`cacheRequestStamp`); never stamp already-fetched data with a newer
  generation. Forward `CacheHost` capabilities through the retiring host on each
  call. Defer hidden-tab cache refreshes via `createVisibleRefresh` /
  `createHiddenDeferral`, and never retry an uncertain optimistic enqueue over
  network fallback. See [`docs/graphql-normalized-cache-plan.md`](docs/graphql-normalized-cache-plan.md)
  and [`crates/client/README.md`](../../crates/client/README.md).
- **Whole-page restyle cost:** Build fails on root-walk CSS selectors
  (`scripts/costly-selectors.ts`): set `::selection` on its color owner and
  place an ancestor class outside `:where()` for `… *` rules (use `[&_*]:`,
  never Tailwind `**:`).
- **Identity, URLs & entity types:** Display/copy user emails via
  `getShownEmail`/`getShownEmailFor` (`@core/user`), never
  `macroIdToEmail`/`idToEmail` (agent teammates use `.invalid` placeholders).
  Open external links only via `openExternalUrl` / `isAllowedLinkUrl`. Task
  projects are `initiative` / `INITIATIVE`; `project` / `PROJECT` is legacy
  Drive folders.
- **Navigation, overlays & agent routes:** Split router mounts routes before
  Solid Router updates location; wait for location match before acting on
  missing query params. Routes are closed to `macro.ui.open` unless marked
  `info: OPEN_TO_AGENTS` in `src/routes/routes.ts` (update server table with
  `UPDATE_AGENT_ROUTE_TABLE=1 bun run test -- src/features/agent-navigation`).
  Touch sheets/dialogs auto-close on navigation (`createCloseOnNavigation`).
- **Reactivity & observability:** Keep `ListEntity` layout fields as getters
  (never dynamic spreads), wrap imperative dialogs in their own `<Suspense>`,
  and instrument view flows via the `instrumentation` skill without driving app
  logic from trace callbacks or recording PII.
- **Browser verification:** Exercise user-visible changes in a real browser —
  typecheck, Biome, and Vitest miss interaction bugs. For flash/remount
  instrumentation, Linux `isolated-network.sh`, and fixture setup, see
  [`docs/playwright-debugging.md`](docs/playwright-debugging.md).

## Related

- Rules (auto-loaded by path): `.agents/rules/web/` (`architecture`, `data`,
  `design-system`, `i18n`, `lexical-nodes`, `libraries`, `mobile`, `solid`,
  `startup-bundle`, `testing`, `ui`, `ui-primitives`).
- Architecture & docs: [`docs/architecture/frontend-features.md`](../../docs/architecture/frontend-features.md)
  · [`docs/agent-guide/README.md`](../../docs/agent-guide/README.md) ·
  [`docs/ios-releases.md`](docs/ios-releases.md) ·
  [`tauri/src-tauri/README.md`](tauri/src-tauri/README.md) ·
  [`src/components/icon/system/README.md`](src/components/icon/system/README.md).
- Skills: `writing-typescript-unit-tests`, `feature-flags`, `instrumentation`,
  `add-tour`, `update-translations`, `local-preview`.

# apps/web

SolidJS web frontend and Tauri native wrapper (macOS CEF, Linux/Windows wry,
iOS, Android). How-to docs live in [`.agents/`](.agents/); rules in
`.agents/rules/web/` load automatically; feature gotchas go in that feature's
`AGENTS.md`, never here.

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
  From repo root: `just check` (type-aware `oxlint`, ast-grep, `checks/`).
- **Unit tests:** `bun run test [path]` ([testing](.agents/testing.md)).
- **Browser suites:** `just test-functional`, `just test-pptx-browser`,
  `just test-signup-browser`, `just test-i18n-browser`, `just test-database-browser`,
  `just test-channels-e2e <instance>`; from the repo root `just email-e2e-browser`.
- **Nix hashes:** Refresh `nix-support/node_modules-hashes.json` (Linux and
  Darwin) when manifests, `bun.lock`, or patches change.

## Map

| Path | Contents |
| --- | --- |
| `src/features/` | Layered features; reference `entity`, `channel`, `block-md`, `next-soup`. Avoid legacy `block-channel`, `block-pdf`. |
| `src/components/` | `ui/` primitives, reusable composites (`view-shell/`, `list/`, …), app shell (`app/`). |
| `src/routes/`, `src/lib/` | Route table; queries, service clients, auth, GraphQL cache, Tauri IPC. |
| `tauri/` | Tauri core, macOS CEF, native plugins (`tauri/AGENTS.md`). |

## Before you build X, read Y

Read the required docs before the first edit; deeper reads when the task
touches them. Every task: [solid](.agents/solid.md), [architecture](.agents/architecture.md).

| Task | Required | Deeper |
| --- | --- | --- |
| New view or screen | [new view](.agents/walkthroughs/new-view.md), [routing and views](.agents/routing-and-views.md), [mobile](.agents/mobile.md) | [performance](.agents/performance.md), `instrumentation` skill |
| New or changed component | [new component](.agents/walkthroughs/new-component.md), [ui components](.agents/ui-components.md), [design system](.agents/design-system.md) | [mobile](.agents/mobile.md), [i18n](.agents/i18n.md) |
| Query, mutation, cache, sync | [data and queries](.agents/walkthroughs/data-and-queries.md), [data](.agents/data.md) | [testing](.agents/testing.md#graphql-cache), `cache-query-review` skill |
| Composer, editor, block | [composer, editor, block](.agents/walkthroughs/composer-editor-block.md), [ui components](.agents/ui-components.md) | [data](.agents/data.md), [mobile](.agents/mobile.md) |
| Styling, copy, tokens | [design system](.agents/design-system.md) | [i18n](.agents/i18n.md), [performance](.agents/performance.md#css-selector-cost) |
| Phone or touch UI | [mobile](.agents/mobile.md) | [native](.agents/native.md) |
| User-visible text | [i18n](.agents/i18n.md) | `update-translations` skill |
| Tests | [testing](.agents/testing.md), `writing-typescript-unit-tests` skill | [debugging](.agents/debugging.md) |
| Startup, bundle, slow UI | [performance](.agents/performance.md) | `perf-investigation` skill |
| Tauri, iOS, Android, WKWebView | [native](.agents/native.md); `tauri/` code: [native releases](.agents/native-releases.md) | [Android](../../docs/development/android.md) |
| Verify or debug in a browser | [debugging](.agents/debugging.md) | `live-debug`, `local-preview` skills |
| Feature flag, tour | `feature-flags`, `add-tour` skills | |

Also: [frontend feature architecture](../../docs/architecture/frontend-features.md)
and the browser [agent guide](../../docs/agent-guide/README.md).

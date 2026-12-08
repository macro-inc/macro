# apps/web

SolidJS web frontend and Tauri native wrapper (macOS CEF, Linux/Windows wry,
iOS, Android). How-to docs live in [`.agents/`](.agents/); rules in
`.agents/rules/web/` load automatically; feature gotchas go in that feature's
`AGENTS.md`, never here.

## Commands

Run from `apps/web` unless noted (`bun` is the package manager and runner):

- **Dev server (deployed dev backend, real data):** `PORT=3003 bun run dev` on a free port in 3000–3009; never kill another session's server.
  Trust `infra/local/certs/ca.pem` or set `MACRO_DEV_HTTPS=false` behind Tailscale Serve.
- **Local backend:** `nix develop --command just run_local --instance <name>`
  from repo root ([running locally](../../docs/development/running-locally.md)).
- **Checks & lint:** `bun run check` (catalogs, cache contracts, tsc, Biome),
  `bun run lint`, `bun run format`, `bun run knip`, `bun run check-entity-icons`.
  From repo root: `just check` (type-aware `oxlint`, ast-grep, `checks/`).
- **Tests:** `bun run test [path]`; browser suites in [browser-suites](.agents/testing/browser-suites.md).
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

Each `.agents/` folder has an `overview.md` with topic-wide rules and one file per pattern.
Read Required before the first edit, and Deeper when the task touches it.
Every task: [solid/](.agents/solid/overview.md), [architecture/](.agents/architecture/overview.md).

| Task | Required | Deeper |
| --- | --- | --- |
| New view or screen | [new view](.agents/walkthroughs/new-view.md), [routing/](.agents/routing/overview.md), [view-shell](.agents/routing/view-shell.md) | [url-state](.agents/routing/url-state.md), [startup-bundle](.agents/performance/startup-bundle.md) |
| New or changed component | [new component](.agents/walkthroughs/new-component.md), [ui-components/](.agents/ui-components/overview.md), [design-system/](.agents/design-system/overview.md) | [primitives](.agents/ui-components/primitives.md) |
| Menu, popover, dialog, toast | [menus](.agents/ui-components/menus.md), [popovers](.agents/ui-components/popovers.md), [dialogs](.agents/ui-components/dialogs.md), [toasts](.agents/ui-components/toasts.md) | [layer-depth](.agents/ui-components/layer-depth.md), [sheets](.agents/mobile/sheets.md) |
| Query, mutation, cache, sync | [data and queries](.agents/walkthroughs/data-and-queries.md), [data/](.agents/data/overview.md), [queries](.agents/data/queries.md) | [optimistic-updates](.agents/data/optimistic-updates.md), [graphql-cache](.agents/data/graphql-cache.md), `cache-query-review` skill |
| Composer, editor, block | [composer walkthrough](.agents/walkthroughs/composer-editor-block.md), [composers](.agents/ui-components/composers.md) | [legacy-blocks](.agents/architecture/legacy-blocks.md) |
| State, effects, async | [state-ownership](.agents/solid/state-ownership.md), [effects](.agents/solid/effects.md), [async-and-owners](.agents/solid/async-and-owners.md) | [state-machines](.agents/solid/state-machines.md), [disposal](.agents/solid/disposal.md) |
| Styling, copy, tokens | [design-system/](.agents/design-system/overview.md), [ui-copy](.agents/design-system/ui-copy.md) | [spacing](.agents/design-system/spacing.md), [css-selectors](.agents/performance/css-selectors.md) |
| Phone or touch UI | [mobile/](.agents/mobile/overview.md), [sheets](.agents/mobile/sheets.md) | [side-panel](.agents/mobile/side-panel.md) |
| User-visible text | [i18n/](.agents/i18n/overview.md) | `update-translations` skill |
| Tests | [testing/](.agents/testing/overview.md), `writing-typescript-unit-tests` skill | [browser-suites](.agents/testing/browser-suites.md) |
| Startup, bundle, slow UI | [performance/](.agents/performance/overview.md), [startup-bundle](.agents/performance/startup-bundle.md) | [css-selectors](.agents/performance/css-selectors.md), `perf-investigation` skill |
| Tauri, iOS, Android | [native/](.agents/native/overview.md), [releases](.agents/native/releases.md), [release-compatibility](.agents/native/release-compatibility.md) | [tauri-ipc](.agents/native/tauri-ipc.md), [webkit-pitfalls](.agents/native/webkit-pitfalls.md) |
| Verify in a browser | [debugging/](.agents/debugging/overview.md), [sign-in](.agents/debugging/sign-in.md) | [flash-and-remount](.agents/debugging/flash-and-remount.md), `live-debug` skill |
| Feature flag, tour | `feature-flags`, `add-tour` skills |  |

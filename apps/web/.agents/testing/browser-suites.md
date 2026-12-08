# Browser suites

Read when adding or running a Playwright spec, building an isolated browser fixture, or verifying UI that unit tests can't reach.

## Where specs go (FE-81)

- **DO** add specs to an existing CI-wired suite under `apps/web/tests/`, or verify the running app with `just run_local` or the `local-preview` skill.
- **DON'T** add `*browser-test*/` directories, HTML roots, or `*.browser.e2e.*` / `*.app.e2e.*` specs under `apps/web/src/`; the existing ones are grandfathered exceptions.
- **DON'T** substitute modules in a test Vite config (`resolve.alias`, `resolveId`); keep the app's module graph, use the shared config, and pass dependencies explicitly.

| Suite | Covers | Run from `apps/web` |
| --- | --- | --- |
| `tests/functional/` | optimistic mutations through the real worker and WASM cache | `just test-functional` |
| `tests/engines/pptx/` | the presentation editor over the real engine and its collaboration | `just test-pptx-browser` |
| `tests/ui/auth/`, `tests/ui/onboarding/` | sign-in, sign-up, onboarding against fake backends | `just test-signup-browser` |
| `tests/ui/i18n/` | menus in every interface language, failing on clipped labels | `just test-i18n-browser` |
| `tests/ui/database/` | database grid layout under remote presence | `just test-database-browser` |
| `tests/channels-e2e/` | channels against a running local stack instance | `just test-channels-e2e <instance>` |
| `tests/email-e2e/` | the built app against the email stack | `just email-e2e-browser` from the repo root |

- **DO** pass Playwright flags through the recipe: `--ui` to step through, `--headed` to watch.
- Inside the Nix shell, run a suite directly as the recipes do: `env -u LD_LIBRARY_PATH bunx playwright test --config <suite>/playwright.config.ts`; Playwright's Chromium can't load the Nix libraries `LD_LIBRARY_PATH` points at.

## Functional suite

- `just test-functional` builds a production-like bundle and serves it with `vite preview`, so a fixture that relies on dev-only behavior fails there.
- CI sets `FUNCTIONAL_TEST_WORKERS` and retries once; locally it runs one worker with no retries.

## Host setup

- **DO** run Vite and Playwright through `tests/view-parity/isolated-network.sh ""` (or explicit ports for stack suites), or `bwrap --dev-bind / / --unshare-net`, on Linux hosts whose interfaces flap (`net::ERR_NETWORK_CHANGED`).
- **DO** set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` for Nix browsers, and `PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH` (or `bunx playwright install webkit`) for WebKit.

## Isolated fixtures

- **DO** call `initializeLexical()` before mounting a Lexical editor, so decorator nodes use the app's renderer registry.
- **DO** set `data-touch-device` on the root and call `applyTheme(id)`; `data-theme-light` alone applies no tokens.
- **DO** include the app's viewport `<meta>` and assert the CSS viewport width for phone layouts; device emulation can keep a desktop layout viewport.
- **DO** keep fixture Vite caches apart from a native preview running alongside.
- **DO** make cache fixtures mount `useSyncLoginCookie`, serve fresh identity and CRM access-proof responses, preserve the source generation on direct cache writes, and include `cacheSessionExchange` in controlled urql clients.

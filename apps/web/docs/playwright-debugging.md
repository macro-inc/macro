## Verifying Changes & Debugging
- Write and run tests incrementally for business logic using `bun run test`.
- You can use the playwright MCP to debug and verify UI changes and general app behavior.
- Delegate to the user to run the app locally and authenticate.
- The app will likely run on `localhost:3000/app`
- When asked to navigate to "the app" with Playwright, go to `/app/component/unified-list` to avoid the signup flow.
- **Before navigating with Playwright**, always generate an access token first using `bun scripts/generate-access-token.ts` or prompt the user to authenticate. Never navigate without authentication set up.
- You can use `console.trace` to debug state and changes in the ui and logic.
- When building out UI features, use playwright to verify UI behavior.
- Use the `bun run test` command to use the vitest test runner. For example, `bun run test -- src/lib/core/tests/date.test.ts -c src/lib/core`

### Playwright Authentication
The app uses cookie-based authentication (`credentials: 'include'`) since `ENABLE_BEARER_TOKEN_AUTH` is false. For Playwright testing, intercept requests and add the Authorization header.

**Steps to authenticate in Playwright:**
1. Run `bun scripts/generate-access-token.ts` to get an access token (requires `.env` with `REFRESH_TOKEN` and `FUSIONAUTH_DOMAIN`)
2. Use `browser_run_code` to set up request interception **before** navigating:
   ```javascript
   async (page) => {
     const token = "YOUR_ACCESS_TOKEN_HERE";
     await page.route('**/*.macro.com/**', async (route) => {
       const headers = {
         ...route.request().headers(),
         'Authorization': `Bearer ${token}`
       };
       await route.continue({ headers });
     });
   }
   ```
3. Navigate to `http://localhost:3000/app/component/unified-list` - you will likely be redirected to `/app/signup` initially
4. **Force navigate again** to `http://localhost:3000/app/component/unified-list` using `browser_run_code`:
   ```javascript
   async (page) => {
     await page.goto('http://localhost:3000/app/component/unified-list', { waitUntil: 'domcontentloaded' });
     return page.url();
   }
   ```
   This second navigation will work because the route interception is now active and auth requests succeed.

**Why this is needed:** The app checks authentication via API calls to `.macro.com` endpoints using `credentials: 'include'`. Without valid cookies or an auth header, `useIsAuthenticated()` returns false and the `Soup` component redirects to `/` → `/signup`. The initial redirect happens before route interception can authenticate the first requests, but forcing a second navigation resolves this.

**Note:** WebSocket connections (for real-time features) won't be authenticated with this approach since Playwright's route interception only works for HTTP/HTTPS. This is fine for most UI testing scenarios.

## Choosing a browser suite

Use an existing CI-wired suite under `apps/web/tests/`, such as
`email-e2e/`, `channels-e2e/`, or `functional/`. Verify other UI changes in
the running app with `just run_local` or the `local-preview` skill.
Keep fake HTML roots and E2E specs out of `apps/web/src/`. Test Vite configs
use the shared app setup and explicit dependencies. Avoid `resolve.alias` and
`resolveId` module substitutions.

The presentation engine suite lives in `tests/engines/pptx/`. The onboarding,
auth, database, i18n, and comments suites live in `tests/ui/`. From `apps/web`, run the
corresponding `just test-*-browser` recipe or pass the suite's
`playwright.config.ts` to `bunx playwright test --config`.

- `just test-functional` builds a production-like bundle of its fixtures and runs Playwright against it, not a dev server (fixtures that depend on dev-only behavior fail there). CI sets `FUNCTIONAL_TEST_WORKERS` and retries once; local runs default to one worker and no retries.
- On Linux hosts whose network interfaces flap (`net::ERR_NETWORK_CHANGED`), run Vite + Playwright through `tests/view-parity/isolated-network.sh ""` (pass `""` for fixture-only suites or explicit ports for stack suites), or `bwrap --dev-bind / / --unshare-net`.
- Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` when using a Nix-provided Chromium binary, and `PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH` (or `bunx playwright install webkit`) for WebKit projects.

### Isolated fixture requirements

- Call `initializeLexical()` before mounting isolated Lexical editor fixtures so decorator nodes use the app's renderer registry.
- Set `data-touch-device` on the root and call `applyTheme` (setting `data-theme-light` alone does not apply theme tokens).
- Include the app's viewport `<meta>` tag and assert CSS viewport width when verifying phone layouts (emulation can otherwise keep a desktop layout viewport).
- Keep fixture Vite caches separate from the native preview when running servers simultaneously.
- Cache fixtures must mount `useSyncLoginCookie`, serve fresh identity and CRM member-access responses, preserve the source generation on direct cache writes, and include `cacheSessionExchange` in controlled urql clients.

## Instrumenting a flash, blank, or remount

A screenshot cannot distinguish a repaint from a remount, and automated browser tabs often run with `document.visibilityState === 'hidden'`, where `requestAnimationFrame` never fires. Tag nodes and record mutations with a `MutationObserver` (replace `SELECTOR` with a selector for the subtree you are investigating, e.g. `.fc` for FullCalendar):

```js
window.__inst = { log: [], seq: 0 };
const I = window.__inst;
const SELECTOR = '<replace-with-subtree-selector>';
const tag = (el) => (el.dataset.instId ||= String(++I.seq));
const idsIn = (nodes) =>
  [...nodes]
    .filter((n) => n.nodeType === 1)
    .flatMap((el) => (el.matches(SELECTOR) ? [el] : [...el.querySelectorAll(SELECTOR)]))
    .map(tag);
const snap = () => [...document.querySelectorAll(SELECTOR)].map(tag).join(',');
I.last = snap();
new MutationObserver((records) => {
  const removed = records.flatMap((r) => idsIn(r.removedNodes));
  const added = records.flatMap((r) => idsIn(r.addedNodes));
  const s = snap();
  if (s !== I.last || removed.length || added.length) {
    I.log.push({ t: Math.round(performance.now()), from: I.last, to: s, removed, added });
    I.last = s;
  }
}).observe(document.body, { childList: true, subtree: true });
```

Trigger the interaction and inspect `window.__inst.log`: the same IDs appearing in `removed` and `added` (or `'1,2,3' → '' → '1,2,3'`) show a detach and re-attach of existing nodes (for example from `<Suspense>` or portal reparenting); fresh IDs are a true remount; an empty log means the matched subtree stayed mounted. Re-running the interaction a second time quickly distinguishes a cold-cache once-per-session settle from a repeat bug.


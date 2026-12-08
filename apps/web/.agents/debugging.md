# Debugging

Verifying and debugging UI in a real browser. Writing browser suites and their
fixtures: [testing](testing.md). No auto-loaded rule covers this; the
[agent guide](../../../docs/agent-guide/README.md) has per-surface steps and
[browser technique](../../../docs/agent-guide/browser-technique.md) has
chrome-devtools MCP lessons: read them, don't repeat them here.

## Verify in a real browser

- Exercise every UI change in a running app: typecheck, Biome, and Vitest miss
  interaction bugs.
- Run the app with `just run_local` (local backend) or the `local-preview`
  skill (gives the user an HTTPS link); `PORT=<port> bun run dev` runs against
  the hosted dev backend (port rules in [`AGENTS.md`](../AGENTS.md)).
- Delegate verification to the `browser-verifier` subagent
  (`.agents/agents/browser-verifier.md`) to keep DOM snapshots out of your
  context; it returns a verdict and screenshot paths.
- For a bug in a running stack (traces, service logs, the shared headless Chrome
  on CDP 9222), use the `live-debug` skill.
- Headless Chromium gets no PostHog flags (see the agent guide); set a normal
  Chrome `userAgent` when a check depends on a flag.
- `console.trace` in a handler or effect shows which caller changed state.

## Signing in

- Local stack (`just run_local`): passwordless email login; the code comes back
  in the login response and the app verifies it itself
  ([login](../../../docs/agent-guide/login.md)). Unauthenticated sessions land on
  `/app/welcome`; after login go to `/app/home`.
- Hosted dev backend (`bun run dev`): use email-code sign-in, or inject a bearer
  token as below.

### Bearer token injection (Playwright)

The app authenticates with cookies (`credentials: 'include'`;
`ENABLE_BEARER_TOKEN_AUTH` defaults to false in
`src/lib/core/constant/featureFlags.ts`), so add the header to requests yourself.

1. `bun scripts/generate-access-token.ts` prints an access token (needs
   `REFRESH_TOKEN` in `.env`; `FUSIONAUTH_DOMAIN` defaults to the dev
   FusionAuth).
2. Before navigating, route API requests through a handler that adds the
   header. Under `bun run dev`, hosted dev APIs are proxied on the page origin
   under `/__macro_dev/` (`src/lib/core/constant/developmentProxy.ts`); with
   `MACRO_DEV_PROXY=false` they go to `*.macro.com` directly.

   ```js
   async (page) => {
     const token = 'ACCESS_TOKEN';
     await page.route('**/__macro_dev/**', async (route) => {
       const headers = { ...route.request().headers(), Authorization: `Bearer ${token}` };
       await route.continue({ headers });
     });
   }
   ```

3. Navigate to `http://localhost:<port>/app/home`. The first load may redirect
   to `/app/welcome` before the interception authenticates; `page.goto` the same
   URL again (`{ waitUntil: 'domcontentloaded' }`) and it loads signed in.
4. WebSockets aren't covered (route interception is HTTP only), so real-time
   updates won't arrive; fine for most UI checks.

From Playwright you can also attach to the shared headless Chrome with
`chromium.connectOverCDP('http://localhost:9222')` (`live-debug` skill), whose
login persists across sessions.

## Instrumenting a flash, blank, or remount

A screenshot can't tell a repaint from a remount, and automated tabs often run
with `document.visibilityState === 'hidden'`, where `requestAnimationFrame` never
fires. Tag nodes and record mutations instead (replace `SELECTOR` with the
subtree, e.g. `.fc` for FullCalendar):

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

Trigger the interaction, then read `window.__inst.log`:

- Same IDs in `removed` and `added` (or `'1,2,3' → '' → '1,2,3'`): existing nodes
  detached and re-attached (e.g. `<Suspense>` or portal reparenting).
- Fresh IDs: a true remount.
- Empty log: the subtree stayed mounted.
- Repeat the interaction quickly: a once-per-session cold-cache settle doesn't
  recur; a bug does.

## Traces

- Correlate a browser action with backend spans in Tempo: the frontend
  propagates `traceparent` (`live-debug` skill,
  [observability guide](../../../docs/agent-guide/observability.md)).
- Production slowness by flow, platform, or version: `perf-investigation` skill
  ([performance](performance.md)).

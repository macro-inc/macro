# Debugging in a browser

Read when verifying a UI change in a running app or debugging a frontend bug.

Not for signing in to a running app: read [sign-in](sign-in.md).
Not for a flash, blank frame, or unexpected remount: read [flash and remount](flash-and-remount.md).

## Verify in a real browser

Typecheck, Biome, and Vitest miss interaction bugs.

- **DO** exercise every UI change in a running app before calling it done.
- **DO** run the app with `just run_local` from the repository root for a local backend, or the `local-preview` skill when the user needs an HTTPS link.
- **DO** run against the hosted dev backend with `PORT=<port> bun run dev` from `apps/web`, picking an unused port in 3000–3009 (`lsof -nP -iTCP:<port> -sTCP:LISTEN -t` prints nothing for a free one).
- **DON'T** kill a dev server another session started; pick another port.
- **DO** treat hosted dev data as real.
- **DO** delegate verification to the `browser-verifier` subagent to keep DOM snapshots out of your context; it returns a verdict and screenshot paths.
- **DO** check light and dark themes, and a phone width (390px with touch emulation) when the change can reach a phone.
- **DO** use the `live-debug` skill for a bug in a running stack: traces, service logs, and the shared headless Chrome on CDP port 9222.

## Drive the page

- **DO** take a fresh snapshot after every navigation or pane change and act only on its element ids; ids go stale when a region re-renders.
- **DO** save large snapshots to a file and search it instead of reading the whole tree into context.
- **DO** click to focus a Macro editor or message composer, then type; they are contenteditable, so `fill` only works on real `<input>`, `<textarea>`, and `<select>` elements.
- **DO** click a menu button again when the menu is missing from the next snapshot; the first click sometimes only focuses it.
- **DON'T** retry a navigation that timed out; wait for text that can only appear once the view has loaded.
- **DO** prefer snapshots over screenshots, and screenshot only when layout is the question.

## Diagnose a failure

- **DO** read console errors and warnings together with the failing `xhr`/`fetch` request; pairing them usually localizes the fault in one step.
- **DO** include `script` requests when the app root is empty: a failed module load stops the entry module from rendering even when the page itself returned 200.
- **DO** add `console.trace()` in a handler or effect to see which caller changed a piece of state.
- **DO** expect a browser restart to invalidate page ids and, with a fresh profile, the sign-in session.

## Traces

- **DO** correlate a browser action with backend spans in Tempo through the `traceparent` header every backend request carries; the response's `x-request-id` identifies the request in service logs.
- **DO** use the `live-debug` skill to find and read the local trace.
- **DO** use the `perf-investigation` skill for production slowness by flow, platform, or app version.

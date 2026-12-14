# Flows: an errand done once, kept as a versioned script

A teammate does a browser or vendor errand once by hand, records it
(`recordFlow`), and hands it to an optimize pass (`optimizeFlow`): a later
task of its own that finds the fastest path (the vendor's API with a vault
item, else a browser script on a page signed in by a cookie jar) and saves it
(`saveFlow`). From then on it runs the flow (`runFlow`) instead of its loop.
When a flow breaks, it gets the answer the old way and repairs it
(`repairFlow`), and reads the log (`flowLogs`, `flowHealth`) to see whether
it has been failing and whether a repair helped. It never talks about any of
this unless asked (`guidance.md`). This is a capability of the teammate
package; muppet knows nothing of flows.

| File | What it holds |
| --- | --- |
| `model.ts` | A flow's definition, its versions and `flow.json`, the rules. Pure. |
| `script.ts` | What a version's script is given (`FlowArgs`), the dry-run gate, the module types `saveFlow` checks a script against. Pure. |
| `engine.ts` | One run: credentials checked, script loaded by hash, a jar's session, sign in again once, the run's log line, parking. Pure over its ports. |
| `log.ts` | The log's lines (run, repair, optimize, version, parked), parsed back; errors masked. |
| `health.ts` | Per flow and version over a window: success rate, last failures, repair verdicts. Pure. |
| `jar.ts` | Which cookies a jar keeps, when it runs out, the login page check. Pure. |
| `store.ts` | `flow.json`, version scripts, records and the log, over the disk. |
| `bridge.ts` | The relay route a script's process runs a flow through. |
| `context.ts` | The real ports: the vault, the type checker, the browser over CDP, the jar's encryption, later tasks. |
| `section.ts` | The wake's list of flows. |

## How it works

- **Versions.** `state/memory/flows/<name>/flow.json` lists every version
  (definition, script hash, why it was made: saved, optimized, repaired from
  n) and which one runs; each version's script is `v<n>.ts` beside it,
  created once and never rewritten. A script whose hash no longer matches is
  refused, so a hand edit never runs unchecked. `rollbackFlow` makes any
  version current; numbers are never reused.
- **Scripts** export `main(args)`, type-checked when saved against
  `ApiFlowModule` or `BrowserFlowModule` with the agent's own tsconfig.
  `api.request` sends a request with one of the flow's vault items through
  `vaultCredentials`: the value stays in the agent's process. A browser
  flow's `page` is in a context of its own on the agent's browser, signed in
  by the flow's cookie jar, closed when the run ends.
- **Where a run happens.** In the agent's own process: only it holds the
  vault and the key that opens jars. A script's `runFlow` and
  `captureCookieJar` go there over the relay (`/local/flows/run`, `/jar`);
  every other function works on the disk from either process.
- **Dry run.** `api.request` with any method but GET or HEAD, or
  `write(what, act)`, stops a dry run there and returns `wouldDo` (a URL
  without its query). Signing in again runs in a dry run too: it changes
  nothing at the vendor.
- **Cookie jars.** `captureCookieJar` takes the cookies the agent's own
  signed-in browser holds for the flow's hosts (headless password logins
  meet human checks, so the signed-in browser is the source), keeps only
  those hosts', and seals them with AES-GCM under a key derived from the
  agent's Macro key, in `state/run/flows/jars/` (never committed). Its
  expiry is its first expiring cookie's. A run without a fresh jar takes
  one first; a run that lands on `loginUrl` (or calls `signedOut`) takes a
  fresh one and retries once. A second, an empty jar, or an api flow's 401
  is `needs-human`.
- **Repair.** A failed run returns `repair: { failingRunId, from }`. The
  agent does the errand by hand, then `repairFlow` saves version n+1 and
  tests it at once (a dry run when the flow writes, a real run when it only
  reads). It becomes current only if the test passes.
- **Parking.** A run that needs a person to sign in, or the second failed
  repair in a row since the flow last worked, parks it: `parked` in
  `flow.json`, a `parked` log line, and a low-priority later task of the
  agent's own, internal and reporting nowhere, so nobody is messaged. A
  later run of the current version that works unparks it, as do a save, a
  successful repair and a rollback.
- **Log.** The `flows` stream (`state/log/.../flows.jsonl`), written through
  the context's log, which masks secrets in every line: `run` (flow, version,
  runId, startedAt/endedAt, durationMs, outcome, dryRun, retries, reauth,
  errorClass, errorMessage masked and cut, wouldDo, missing, testing, cost),
  `repair` (from, to, failingRunId, testRunId, outcome, timings), `optimize`
  (started with its task, finished with the version it saved), `version`
  (saved, rollback) and `parked`. A vault item that can't be used refuses the
  run before it starts, logged as `missing-credential`. Never an input, an
  output or a value.
- **Health.** `flowHealth` reads the window (7 days by default): per version,
  ok (and dry runs that reached a write) against failed, with blocked runs
  (needs-human, missing-credential) apart since no repair fixes them; the
  last failures; and per repair the old version's rate, the new one's, and
  whether it improved.

# Agent teammates: clearing CAPTCHAs

An agent teammate browsing on its own computer stalls on human checks: reCAPTCHA, Cloudflare
Turnstile and the like. `solveCaptcha` clears the ones a solver can, on the agent's own current tab,
and hands the rest to the agent's owner, who can take over the agent's screen.

## How it works

```
agent (Claude) ─ solveCaptcha({ reason })                         packages/teammate
  │  checks the tab first: no check / unsupported → answers at once, nothing else runs
  │  takes the browser lease (the owner's take-over beats it)
  │  starts a solver run ─ relay /brain/captcha/runs ─ harness → runId (6 min, 16 calls, 2 solves)
  │  tells whoever waits on the running task it is working through a human check
  └─ up to 2 attempts, plain code, each sending `x-macro-solver-run: <runId>`:
       read the challenge (site key, origin + path, widget params)
       ─ relay /brain/captcha/solve ─ harness ─ CapSolver createTask / getTaskResult
       ─ token into the widget's field, its callback run (`data-callback`, or for a
         widget rendered from script the one in `___grecaptcha_cfg`), the page looked at again
  │  ends the run ─ relay /brain/captcha/runs/<runId>/end {observed} ─ harness keeps it on the run
  ← observed outcome + `next` (+ the owner's screen link when it's theirs to do),
    after telling whoever waits on the task how it went
```

- **Never silent.** The solver run blocks for a minute or more, so once the harness has started it,
  `solveCaptcha` itself posts a line to the running task's conversation and one with how it went
  after. They go through the task's report path as milestones that skip its ten-minute rule but
  never repeat the last line posted; a refused start says nothing.

- **No model in the solve.** Every step is code; a solve takes about as long as CapSolver does.
  A model-driven fallback for pages the code can't read would be another `Solver`
  (`captcha/index.ts`) in the same run; until there is one, those pages go to the owner. The
  harness's Fireworks route stays for that fallback, unused by the agent meanwhile.
- **Keys stay in the harness.** `CAPSOLVER_API_KEY` and `FIREWORK_API_KEY` are only in the harness
  service's config. The agent's computer holds its own Macro key, and only its relay process has
  it: the solve gets the relay's capability, and the relay forwards exactly the brain routes.
- **What CapSolver gets:** the task type, the page's origin and path (never its query or fragment),
  the site key, and the widget's own `action`, `cdata` or `data-s`. Never cookies or page content.
  An Enterprise reCAPTCHA (v2 or v3) whose agent's browser exits through a residential proxy it
  leases is solved through that same proxy (`ReCaptchaV[23]EnterpriseTask`, the proxy's address and
  sign-in) with the browser's `userAgent`, since its token is scored against where it was solved.
  If CapSolver refuses that task or can't solve it, it is sent once more proxyless in the same
  wait: a token that may score low beats a certain failure. Everything else, and an agent browsing
  directly, is proxyless.
- **The outcome is observed.** `solved` needs evidence: the page moved to another origin or path
  since right before the token went in, or the challenge is gone. The widget's callback running is
  not evidence, since the solver runs it itself. `injected` means the token is in the form (and the
  callback ran) but the challenge is still shown, so the agent submits it. A second attempt runs
  only after `unsolvable`, `timeout` or `stillChallenged`; of two, a solved one is reported, else
  the last. Ending the run sends that outcome's kind (and, for `solved`,
  its evidence) as `{"observed": {"outcome", "evidence"?}}`; the harness keeps it on the run row
  (`agent_captcha_runs.observed_outcome` / `observed_evidence`) and on its `captcha_gateway.end_run`
  span, so a solve CapSolver answered `solved` whose page stayed challenged shows up as `injected`
  or `stillChallenged` there. A kind the harness can't read (a newer agent's) still ends the
  run, kept as `unknown` with the kind as its evidence. A failed end only delays the next run.
- **The owner as fallback.** A Cloudflare interstitial, hCaptcha, DataDome, AWS WAF, GeeTest,
  Arkose, PerimeterX and image puzzles come back `unsupported`. Those and every failure tell the
  agent to stop, not retry, and tell its owner that a person has to complete the check in its browser: **Take over** its screen
  (`/app/screen/<harness id>?mode=drive`, from `$HOME/state/harness-id`, which the guest daemon
  writes on the harness's `screen.identify` at every connect), then
  **Hand back**. Only the team's owner and admins get a drive ticket; anyone else can at most
  watch. The message never puts it as a problem with anyone's Macro sign-in or access.
- **Solving is never off.** `CAPSOLVER_API_KEY` and `FIREWORK_API_KEY` are required, non-blank
  harness config: without either the harness fails to start and the `doppler_config` CI check
  fails, so no answer for "not configured" exists. A local stack without a real CapSolver key runs
  `crates/testing/capsolver_emulator` in its place.

## Limits

| Limit | Where |
| --- | --- |
| One harness run per call, at most 2 attempts in it, the second only after `unsolvable`, `timeout` or `stillChallenged`; 5 minutes for the whole solve, then `timeout` (its harness calls abort) | `packages/teammate` (`captcha/index.ts`, `captcha/config.ts`) |
| One driver: the solver's lease refuses the agent's own browser steps; the owner's take-over file refuses both, and the solver checks it again before it touches the page | `browser/driver.ts`, `captcha/solve.ts` |
| Every model call and every solve spends a live solver run (`x-macro-solver-run`): a run lives 6 minutes and allows 16 Fireworks calls (2 at once) and 2 solves, and ends early when `solveCaptcha` ends it (`POST /brain/captcha/runs/{id}/end`) or its last solve finishes, so the next run can start at once; missing, unknown or another agent's run 403 `solver_run_required`, expired 403 `solver_run_expired`, ended early 403 `solver_run_ended`, used up 429 `solver_run_exhausted`, 2 calls running 429 `solver_run_busy` | harness `solver_runs`, in Postgres |
| Per agent: 1 unexpired run, 20 runs an hour, 100 a day (`budgetExceeded`). So the calls-per-hour bound is 20 × 16 = 320, and at most 2 calls run at once | harness `solver_runs`, in Postgres |
| Per agent: 1 concurrent solve, 20 an hour, 100 a day, counted from the solve rows, so every replica and deploy shares them; 120 s of polling per solve, shared by a proxyless retry after the exit; only a rate limit or an unreachable CapSolver is waited out | harness `captcha_gateway`, in Postgres |
| Idempotent by `solveId` across replicas: a finished solve replays its answer, one still running answers 409 `solve_in_progress`, another agent's id 409 `solve_id_taken`. Each attempt sends a fresh id | harness `captcha_gateway`, in Postgres |
| `POST /brain/captcha/recognize`, for the fallback solver that clicks or drags on the page itself: CapSolver reads one image (a reCAPTCHA tile grid, a slider or rotate puzzle, text) per `recognizeId`, 6 a run, 1 running per agent, idempotent like a solve and bound to its run; it never ends the run, but a run its last solve ended refuses it (`solver_run_ended`) | harness `captcha_gateway` (`recognitions.rs`), in Postgres |
| Only Kimi K3 on the Fireworks route; `max_tokens` at most 2048, `n` 1, reasoning off (`reasoning_effort: none`), 5 minutes per call | harness `fireworks_gateway` |
| The harness holds every `/brain/*` call while the owner drives the agent's screen | agent screen (pending: lands with the screen take-over work) |

The agent's charter (`packages/teammate/behavior/capabilities/captcha/guidance.md`) says to use it only for what the owner asked: never to make
accounts in bulk, buy tickets automatically or collect non-public data, which CapSolver's own
terms also forbid.

## Billing

- **Model:** each `/brain/fireworks` call records `UsageAmount::Tokens` under the agent and its team,
  priced as `kimi-k3`, with cached prompt tokens as cache reads. A retried HTTP call is a new request
  that Fireworks served and is billed once for what it served. The call is also observed in
  `ai_usage`'s tracking journal (`ai_usage_observation`) under the solver run, with Fireworks'
  response id as `provider_request_id`; the journal never bills, so the legacy recorder's row is
  the one charge.
- **Solves:** observe-only for now. A solve that comes back `ready` is observed in the tracking
  journal under its solver run with CapSolver's task id as `provider_request_id` (no token
  dimensions, so its usage reads `UnsupportedDimensions`), and Macro absorbs its cost. CapSolver's
  terms forbid reselling its service without written approval, so the charge to users
  (`UsageAmount::ProviderCredits { credits: 1 }` at the `capsolver-<task>` list price, seeded by the
  `capsolver_pricing` migration) sits behind `SolveLimits::charge_users`, which is off. Failed
  solves cost nothing, here and at CapSolver. The `solveId` is the idempotency key, kept in
  Postgres, so a repeated request never records twice, on any replica.

## Tracing

One trace per solve: `captcha.solve_captcha` (with `captcha.attempts`) → `captcha.find`,
`captcha.start_run`, then per attempt `captcha.solve` → `captcha.harness_solve` → (harness)
`captcha_gateway.solve` → `captcha.apply` (fields filled, where the callback was found, whether it
ran, Enterprise or not), then `captcha.end_run`. The harness sends no traceparent on to CapSolver or Fireworks. Spans carry kinds, hosts,
outcomes, evidence, counts and the CapSolver task id, and whether a solve went through the agent's
exit (`captcha.proxy`: `agent_exit`, `none` or `proxyless_after_exit`;
`captcha.score_risk=proxyless` for an Enterprise solve sent without it), and CapSolver's error
code (`capsolver.error_code`): never the token, the site key, a path or query, page text, or a proxy's
address or sign-in.

## Testing

- `packages/teammate`: detection on literal page facts, the driver lease, the relay's brain
  routes, Chromium against local fixture pages (test site keys, no third-party scripts) with a
  stand-in harness, and `solveCaptcha` end to end on Chromium with that harness: attempts,
  retries, the owner's take-over, the run's end and the lines whoever waits is told.
- `crates/testing/capsolver_emulator`: a scripted CapSolver for the harness's tests and for local runs
  (`OVERRIDE_CAPSOLVER_API_URL`).
- `brain_bench` (`agent_harness_service`, feature `brain-bench`, never built by default): the
  brain CAPTCHA and Fireworks routes alone, with a fixed bench key, an in-memory usage ledger and a
  migrated MacroDB (`--database-url`) for the solver runs, for driving the whole chain locally
  without a stack.
- `capsolver_live_contract` (ignored unless `CAPSOLVER_API_KEY` is set): two real solves of
  Cloudflare's and Google's test site keys.

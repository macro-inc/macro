# Captcha: clearing a human check on the agent's own tab

`solveCaptcha` clears a reCAPTCHA (v2, v3) or Cloudflare Turnstile check on the browser's current
tab, and says what the page did after. Anything else and any failure go to a person: the agent stops
without retrying and asks its owner to Take over the screen, complete the check, and Hand back
(`handOff` in `index.ts`).

```
solveCaptcha ─ driver lease (browser/driver.ts) ─ harness run (relay /brain/captcha/runs)
  up to 2 attempts, plain code (solve.ts):
    detect → relay /brain/captcha/solve → harness → CapSolver → inject + callback → observe
  then, after injected / stillChallenged / a picture puzzle, the fallback (fallback.ts):
    one capped Pi side run with typed page tools → observe
```

| File          | What it holds                                                                                |
| ------------- | -------------------------------------------------------------------------------------------- |
| `detect.ts`   | Which check a page shows, from facts read off it. Pure.                                      |
| `page.ts`     | The page side over CDP: read the facts, inject the token, run the widget's callback (`data-callback`, or reCAPTCHA's own `___grecaptcha_cfg` for a widget rendered from script), settle. |
| `brain.ts`    | The harness's solve route, through the relay; its answers are parsed, refusals are values.   |
| `solve.ts`    | One solve start to finish, and the observed outcome.                                         |
| `fallback.ts` | The model-driven fallback: when it runs, its tools, its caps, and the outcome code observes. |
| `controls.ts` | The page's controls for the fallback's model: refs, roles, short labels; look, click, drag.  |
| `index.ts`    | `solveCaptcha`: the lease, a detect first, the run and its attempts, the answer with `next`. |

- **Code first, a model only as a fallback.** The plain solve is all code: find the widget, have
  the harness solve it, put the token in and run the widget's callback, look again. Only when it
  ends `injected` (on a widget with something to click: never v3 or invisible v2), `stillChallenged`,
  or `unsupported` for a picture or slider puzzle (`detect.ts`
  reads a 9- or 16-image grid or a slider inside a captcha-named element) does the fallback run:
  one Pi side run (`context/side.ts` `sideRuns`) in the same harness run, under the same lease,
  on `config.fallback.model` (`anthropic/claude-haiku-4-5` unless set), capped at 60 s and 6 turns,
  its cost on the daily ledger. Its session is in memory only, and its only tools are the
  fallback's own (`snapshot`, `screenshot`, `click`, `drag`, `recognize` through the harness's
  `/brain/captcha/recognize`, `solveToken` once and `inject` when the page has a token widget, an
  optional `clicker` port, and `done`): no bash, files or repository. Each tool checks the owner's
  take-over first, and a take-over stops the run. It drives the tab the check was found on.
- **Only the check's own controls** (`controls.ts`). A ref is handed out only for an element inside
  the check's own frames, its widget or its puzzle container, or for a button beside the widget (same
  form or container, or within 150 px) whose whole label submits a check (Verify, Continue, Next,
  Confirm, I'm not a robot; Submit only in the widget's own form). A deny list wins everywhere: buy,
  pay, order, checkout, delete, remove, cancel, subscribe, transfer, send, money and the like. The
  same test runs again in the page before every click, drag or screenshot, so a ref the page copied
  onto another element gets nothing; refs carry a per-run prefix and only handed-out ones are looked
  up. A clicker port must ask `mayClickAt` before each click. The solver gets only a puzzle's, tile's,
  widget's or slider's picture.
- **Budget first.** Before the run, the owner's day must have room for its worst case (6 turns times
  `config.fallback.turnUsd`, an estimate for the configured model); otherwise it never starts and
  the answer is `budgetExceeded` (`daily`), handed off as usual. What a run spends is still recorded
  after.
- **Code decides the outcome.** The model's words decide nothing: the page is looked at after, as
  the plain solve does (a check that looks gone is read twice), and a failure hands off with a typed
  `why`. A fallback that throws leaves the plain outcome standing.
- **No key here.** CapSolver's key stays in the harness. The agent reaches it through the relay
  with the relay's capability.
- **What CapSolver gets:** the task type, the page's origin and path (no query or fragment), the
  site key, and the widget's action, cdata or `data-s`. Never cookies, page text, a proxy or a user
  agent.
- **The outcome is observed.** `solved` needs evidence: the page moved to another origin or path
  since right before the token went in, or the challenge is gone. The widget's callback running is
  not evidence (the solver runs it). `injected` means the token is in the form and the challenge is
  still shown. What `solveCaptcha` returns is the best attempt: a solved one, else the last.
  Ending the run tells the harness that outcome's kind (and a `solved`
  one's evidence, nothing else of it), which it keeps on the run; a failed end doesn't fail the call.
- **Bounded.** One harness run per call and at most 2 attempts; a second only after `unsolvable`,
  `timeout` or `stillChallenged`. The whole solve has a 5-minute deadline (`config.ts`): past it,
  the harness calls abort and `solveCaptcha` answers `timeout`, inside the driver lease's 7-minute
  staleness. The harness enforces each agent's solve budgets.
- **One driver.** The solver holds the browser lease for the run, so the agent's own browser steps
  refuse while it does. The owner's take-over (`$HOME/state/screen-driver`, written by the harness)
  beats both, and each attempt checks it again before it touches the page.
- **Never silent.** The run blocks for a minute or more, so once the harness has started it, `solveCaptcha`
  tells whoever waits on the task under way a line, and one with how it went after (also when the
  run throws). It goes through `tellRunningTask` in `later`, the one place this area depends on
  another: the running agent's task (its boot id from the boot record, so a run a restart cut off is
  nobody's), as milestones that skip the ten-minute rule but never repeat the last line posted. A
  refused start says nothing: nobody waited. No task running (a shell): nobody is told.
- **Spans:** `captcha.solve_captcha` (with `captcha.attempts`, and `captcha.fallback` when it ran),
  `captcha.fallback` (trigger, model, turns, per-tool counts, end, outcome, `cost_usd`, elapsed)
  with a `captcha.fallback.tool` child per tool call, `captcha.solve` per attempt,
  `captcha.harness_solve` and `captcha.apply` (what putting the token in did: fields filled, where
  the callback was found, whether it ran), with the kind, host, outcome, evidence and CapSolver
  task id. Never the token, site key, path or query.

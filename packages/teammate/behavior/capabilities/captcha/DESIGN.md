# Captcha: clearing a human check on the agent's own tab

`solveCaptcha` clears a reCAPTCHA (v2, v3) or Cloudflare Turnstile check on the browser's current
tab, and says what the page did after. A failure that a fresh challenge may clear is tried again by
the agent itself, after reloading the page, up to 3 tries for one page in 30 minutes (`tries.ts`,
counted per origin and path on disk; a solved page starts over). Anything else, and a failure once
the tries are spent (`tooManyTries`), go to a person: the agent stops and asks its owner, in one
message (its blocker in a task, its reply in a reply), to Take over the screen, complete the check,
Hand back and reply (`handOff` in `index.ts`, words in
`hand-off.md`). Why it goes to a person is a `HandOffWhy` key, one of our own sentences in
`why-*.md`: a solver (a model-driven fallback, say) names one, never its own words, so page text
never reaches the agent this way.

```
solveCaptcha ─ driver lease (browser/driver.ts) ─ harness run (relay /brain/captcha/runs)
  up to 2 attempts, plain code (solve.ts):
    detect → relay /brain/captcha/solve → harness → CapSolver → inject + callback → observe
  then, after injected / stillChallenged / a picture puzzle / no token, the fallback (fallback.ts):
    one capped Pi side run with typed page tools → observe
```

| File          | What it holds                                                                                |
| ------------- | -------------------------------------------------------------------------------------------- |
| `detect.ts`   | Which check a page shows, from facts read off it. Pure.                                      |
| `page.ts`     | The page side over CDP: read the facts, inject the token, run the widget's callback (`data-callback`, or reCAPTCHA's own `___grecaptcha_cfg` for a widget rendered from script), settle. |
| `isolated.ts` | Runs a reading in a DevTools isolated world, with built-ins the page can't rewrite. Every reading that decides what a check is, or whether it is gone, goes through it. |
| `brain.ts`    | The harness's solve route, through the relay; its answers are parsed, refusals are values.   |
| `solve.ts`    | One solve start to finish, and the observed outcome.                                         |
| `fallback.ts` | The model-driven fallback: when it runs, its tools, its caps, and the outcome code observes. |
| `controls.ts` | The page's controls for the fallback's model: refs, roles, short labels; look, click, drag.  |
| `submit.ts`   | After a solve the page took in place, the page's own submit: what it got back, as one span.  |
| `submit-process.ts` | That watch as a detached process of its own, which outlives the script that solved.    |
| `index.ts`    | `solveCaptcha`: the lease, a detect first, the run and its attempts, the answer with `next`. |

- **Code first, a model only as a fallback.** The plain solve is all code: find the widget, have
  the harness solve it, put the token in and run the widget's callback, look again. Only when it
  ends `injected` (on a widget with something to click: never v3 or invisible v2), `stillChallenged`,
  `unsupported` for a picture or slider puzzle (`detect.ts`
  reads a 9- or 16-image grid or a slider inside a captcha-named element), or with no token at all
  (`unsolvable`, `timeout`, or a `vendorError` other than a blocked key or no balance, trigger
  `tokenFailed`: it ticks the box and clears the grid) does the fallback run:
  one Pi side run (`context/side.ts` `sideRuns`) in the same harness run, under the same lease,
  on the `vision` role's model (`agent/roles.ts`, thinking off), capped at 60 s and 10 turns,
  its cost on the daily ledger. Its session is in memory only, and its only tools are the
  fallback's own (`snapshot`, `screenshot`, `click`, `drag`, `recognize` through the harness's
  `/brain/captcha/recognize`, `solveToken` once and `inject` when the page has a token widget, an
  optional `clicker` port, and `done`): no bash, files or repository. Each tool checks the owner's
  take-over first, and a take-over stops the run. It drives the tab the check was found on.
- **Only the check's own controls** (`controls.ts`). Middle option, pending the owner's final call: a ref
  is handed out only for an element inside the check's own frames, its widget (a `data-sitekey`
  element that is none of the page's controls, forms or regions and holds no page fields), its
  puzzle (a captcha-named element holding a 9- or 16-tile grid or a slider and no form, link or page
  field), or a button every label of which only answers the check (Verify, I'm not a robot, I am
  human, and a short table of translations) in the widget's form (one asking nothing else, such as
  a code) or, with no form, within 150 px of a visible widget. Never Continue, Confirm, Submit or
  Next: the page's own action, which the calling agent presses knowing its owner's intent. When the
  same widget still holds the token and the page waits on such a button, the fallback ends
  `injected` (submit the form), not a hand-off. A deny list wins over every label of the control
  and every control around it, and a label whose control is elsewhere is never ours.
- **Judged where it lands.** A click moves the pointer first (on one DevTools session), waits a
  frame, hit-tests the point through shadow roots (CDP `DOM.getNodeForLocation`), judges that node
  the same way (it and every control around it, through shadow hosts), requires it to be the meant
  control or a check frame (by the URL the browser loaded in it, never the page's `src`; the
  widget's own box is never pressed), then presses and releases on the same session with nothing in
  between. A drag starts only on a slider, tile, puzzle or check frame, must end inside its own
  puzzle, track or frame, and its end is judged again before release (else it goes back and lets go
  where it began). A ref the page copies or plants gets nothing. A clicker port clicks only through
  `clickAt`, which does the same; its own model spend is outside the budget check. Every judgment
  (labels, allow and deny lists, widget, frame and label checks, the landing point, the waiting
  button, the token field) runs in a DevTools isolated world of its frame (`isolated.ts`), so a page
  that rewrites built-ins (`RegExp`, `closest`) can't change a verdict; refs are DevTools node ids,
  never marked in the page. The solver gets only a
  puzzle's, tile's, widget's or slider's picture.
- **Budget first.** Thinking is off for side runs; every request asks for at most 1,024 tokens out
  (in its API's own field; a model whose API isn't known here never runs) and none estimated over
  60,000 in is sent (images by their size at the costliest provider's rate, ASCII text at three characters a token, other characters one each, plus 1,000 for the request itself); a model that can't run with thinking off never starts; with 10
  turns and the model's catalog price that is the run's worst case (about $1.25 at the default
  model's price, input at its dearest: twice the input rate), which the day must have room for before it
  starts; otherwise the answer is `budgetExceeded` (`daily`), handed off as usual. Like a wake's
  check, it reads what has finished, so runs in flight can still take the day over. What a run
  spends is recorded after. `injected` also needs the token to be under 90 s old.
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
  The page gets 5 s to navigate after the token, except when the widget's callback ran: then it
  is looked at after about 1 s, unless its own site's requests are still in flight or a navigation
  has started, in which case the wait goes on (up to 5 s) until it is quiet or it navigates. A page
  that only enables its button answers fast; one that checks the token with its server and then
  redirects is still seen navigating. Timers the callback sets while it runs are waited for too
  (up to 5 s), so a page that moves on `setTimeout(next, 2000)` is also seen navigating.
  Ending the run tells the harness that outcome's kind (and a `solved`
  one's evidence, nothing else of it), which it keeps on the run; a failed end doesn't fail the call.
- **Bounded.** One harness run per call and at most 2 attempts; a second only after `unsolvable`,
  `timeout` or `stillChallenged`. Across calls, 3 tries per page in 30 minutes, each on a fresh
  challenge after a reload, then a person. `unsupported`, `budgetExceeded` and `refused` go to a
  person at once. An owner's explicit "try again" is always honoured: the agent calls with
  `ownerAsked: true`, which starts the page's tries over (`captcha.owner_asked` on the span). The whole solve has a 5-minute deadline (`config.ts`): past it,
  the harness calls abort and `solveCaptcha` answers `timeout`, inside the driver lease's 7-minute
  staleness. The harness enforces each agent's solve budgets.
- **On the work log.** Each check the agent meets is a `captcha` row on its work log
  (`logSeen` in `../work-log`, the challenge's kind and the outcome, nothing of the page),
  written by `index.ts`, never the model. A failed write is logged in the `work-log` stream
  and never changes the answer.
- **One driver.** The solver holds the browser lease for the run, so the agent's own browser steps
  refuse while it does. The owner's take-over (`$HOME/state/screen-driver`, written by the harness)
  beats both, and each attempt checks it again before it touches the page. While the run waits on
  the solver, it looks for a take-over every `ownerPollMs` (1 s, `watchOwner`): one ends the run
  at once as `ownerDriving`, stops the harness calls, and tries nothing more, even after the
  hand-back, since what an attempt would find then is the owner's work, not a check gone by
  itself (`captcha.owner_took_over` on the span).
- **Never silent.** The run blocks for a minute or more, so once the harness has started it, `solveCaptcha`
  tells whoever waits on the task under way a line, and one with how it went after, except when the
  check goes to a person: then the agent's one hand-off message says it, so the owner reads the start
  line and that message, never a third (`captcha.outcome_line=handOff` on the span). It goes through `tellRunningTask` in `later`, the one place this area depends on
  another: the running agent's task (its boot id from the boot record, so a run a restart cut off is
  nobody's), as milestones that skip the ten-minute rule but never repeat the last line posted. A
  refused start says nothing: nobody waited. No task running (a shell): nobody is told.
- **Spans:** `captcha.solve_captcha` (with `captcha.attempts`, `captcha.page_kind` (`google_sorry` for Google's unusual-traffic page, else `other`), `browser.exit` (`residential` or `direct`, the network that met the check), `captcha.data_s` for a reCAPTCHA v2, and `captcha.fallback` when it ran),
  `captcha.fallback` (trigger, model, turns, per-tool counts, end, outcome, `cost_usd`, elapsed)
  with a `captcha.fallback.tool` child per tool call, `captcha.solve` per attempt,
  `captcha.harness_solve` and `captcha.apply` (what putting the token in did: fields filled, where
  the callback was found, whether it ran), with the kind, host, outcome, evidence and CapSolver
  task id. Never the token, site key, the challenge page's path, or any query.
- **Read where the page can't lie.** The facts `detect` reads (widgets, markers, scripts, title, a puzzle)
  and the count of fields holding the token are read in a DevTools isolated world (`isolated.ts`),
  whose `querySelectorAll`, `getAttribute`, `value` and `document.title` are its own: a page that
  rewrites its built-ins can't make its widget look gone. The frame list is the browser's own, and a
  check whose own frame is still listed isn't gone, whatever its DOM says. "Navigated" means a new
  document loaded (the main frame's loader changed), never a `pushState`. The page still owns its
  DOM: a widget with no frame of its own (bare markup) that the page removes reads as gone. Filling
  the fields and running the callback stay in the page's world: the callback is the page's own.
- **The page's own submit.** After an `injected` or `challengeGone` solve, the agent presses the
  page's Continue itself, seconds later. A detached process (`submit-process.ts`, started through
  `CaptchaPorts.watchSubmit`) watches the solved tab, over a DevTools connection of its own and
  never the browser lease, for up to 2 minutes (`submitWatchMs`) for the first POST or PUT document,
  XHR or fetch Chrome counts the same site as the page (an XHR or fetch only when a press started
  it, so not the page's analytics or polling). It records one span, `captcha.page_submit`
  (a child of the solve's): run and solve ids, method, host and path (no query), status, the time
  since the token went in, how late the watch started, and a top-level `error` or `code` from a JSON answer when it is a short
  code (`^[a-z0-9_.-]{1,64}$`), read from at most 64 KB and never kept otherwise; or
  `captcha.submit.seen=false`. It disconnects at that answer, when the tab closes, when its time is
  up, or on SIGTERM. It never blocks or fails the solve.

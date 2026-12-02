# Captcha: clearing a human check on the agent's own tab

`solveCaptcha` clears a reCAPTCHA (v2, v3) or Cloudflare Turnstile check on the browser's current
tab, and says what the page did after. Anything else and any failure go to a person: the agent stops
without retrying and asks its owner to Take over the screen, complete the check, and Hand back
(`handOff` in `index.ts`).

```
solveCaptcha ─ driver lease (browser/driver.ts) ─ one `opencode run` (Kimi K3)
  model: relay /brain/fireworks/v1 → harness /brain/fireworks → Fireworks
  tools: mcp.ts only (detect_captcha, solve_captcha), every OpenCode tool off
    solve_captcha: detect → relay /brain/captcha/solve → harness → CapSolver → inject → observe
```

| File          | What it holds                                                                                |
| ------------- | -------------------------------------------------------------------------------------------- |
| `detect.ts`   | Which check a page shows, from facts read off it. Pure.                                      |
| `page.ts`     | The page side over CDP: read the facts, inject the token, run the widget's callback (`data-callback`, or reCAPTCHA's own `___grecaptcha_cfg` for a widget rendered from script), settle. |
| `isolated.ts` | Runs a reading in a DevTools isolated world, with built-ins the page can't rewrite. Every reading that decides what a check is, or whether it is gone, goes through it. |
| `brain.ts`    | The harness's solve route, through the relay; its answers are parsed, refusals are values.   |
| `solve.ts`    | One solve start to finish, and the observed outcome.                                         |
| `mcp.ts`      | The solver's stdio MCP server; it appends each attempt's outcome to the run's record file.   |
| `opencode.ts` | The OpenCode run: inline config, relay-only provider, `captcha` agent, nothing else.         |
| `index.ts`    | `solveCaptcha`: the lease, a deterministic detect first, the run, the answer with `next`.    |

- **No key here.** CapSolver's and Fireworks' keys stay in the harness. The guest sends the agent's
  own Macro key, and only the relay holds it: OpenCode and the MCP server get the relay's capability.
- **What CapSolver gets:** the task type, the page's origin and path (no query or fragment), the
  site key, and the widget's action, cdata or `data-s`. Never cookies, page text, a proxy or a user
  agent.
- **The outcome is observed.** `solved` needs evidence: the page moved to another origin or path
  since right before the token went in, or the challenge is gone. The widget's callback running is
  not evidence (the solver runs it). `injected` means the token is in the form and the challenge is
  still shown. What `solveCaptcha` returns is the best attempt in the MCP server's record file,
  never the model's text. Ending the run tells the harness that outcome's kind (and a `solved`
  one's evidence, nothing else of it), which it keeps on the run; a failed end doesn't fail the call.
- **Bounded.** One OpenCode run per call, at most 8 model steps and 2 solves, and 5 minutes,
  enforced by `timeout` inside the sandbox so OpenCode and its MCP server stop too. No
  subagents, shell, files or web. The harness enforces each agent's solve budgets.
- **One driver.** The solver holds the browser lease for the run, so the agent's own browser steps
  refuse while it does. The owner's take-over (`$HOME/state/screen-driver`, written by the harness)
  beats both, and the MCP server checks it again before it touches the page.
- **Never silent.** The run blocks for minutes, so once the harness has started it, `solveCaptcha`
  tells whoever waits on the task under way a line, and one with how it went after (also when the
  run throws). It goes through `tellRunningTask` in `later`, the one place this area depends on
  another: the running agent's task (its boot id from the boot record, so a run a restart cut off is
  nobody's), as milestones that skip the ten-minute rule but never repeat the last line posted. A
  refused start says nothing: nobody waited. No task running (a shell): nobody is told.
- **Spans:** `captcha.solve_captcha` and `captcha.solve`, with the kind, host, outcome, evidence
  and CapSolver task id. Never the token, site key, path or query.
- **Read where the page can't lie.** The facts `detect` reads (widgets, markers, scripts, title)
  and the count of fields holding the token are read in a DevTools isolated world (`isolated.ts`),
  whose `querySelectorAll`, `getAttribute`, `value` and `document.title` are its own: a page that
  rewrites its built-ins can't make its widget look gone. The frame list is the browser's own, and a
  check whose own frame is still listed isn't gone, whatever its DOM says. "Navigated" means a new
  document loaded (the main frame's loader changed), never a `pushState`. The page still owns its
  DOM: a widget with no frame of its own (bare markup) that the page removes reads as gone. Filling
  the fields and running the callback stay in the page's world: the callback is the page's own.

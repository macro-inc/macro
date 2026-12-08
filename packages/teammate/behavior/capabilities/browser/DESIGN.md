# Browser: the agent's own

The computer's Chromium, which the image runs as the `macro-agent-browser` service on the agent's
display (`:1`, the one computer use drives and a call's share shows), with a profile that keeps
what the agent signs in to. DevTools at `MUPPET_BROWSER_CDP_URL` (the image sets
`http://127.0.0.1:9223`, loopback only; startup defaults to that when it is unset).

| File         | What it holds                                                                                                   |
| ------------ | --------------------------------------------------------------------------------------------------------------- |
| `config.ts`  | The endpoint (from startup), and where screenshots, downloads and long snapshots go.                            |
| `browse.ts`  | The steps, each a `browser.step` span refused while someone else drives; untrusted wrapping; `onPage`. Pure.    |
| `session.ts` | The real session: one Playwright connection, the current tab, events, dialogs, settling, snapshots. Only `context.ts` uses it. |
| `files.ts`   | A sandboxed script's screenshot and upload files, opened where they really are, links resolved.                |
| `bridge.ts`  | How a script's process sends its steps to the agent's session over the relay (`/local/browser/step`, and `/local/browser/save` for `saveToVault`). |
| `context.ts` | The ports: in the agent's process the session, served on the relay; in a script's process the bridge.        |
| `driver.ts`  | Who drives the screen: the agent, its owner (the harness's take-over file), or the CAPTCHA solver.              |
| `busy.ts`    | The busy marker: a file per use of the browser while it runs, so the image restarts it only when quiet.        |
| `index.ts`   | The functions the agent calls; `prompt.md` is the module's docs.                                                |
| `fast/`      | The fast loop behind `runSubgoal`: candidates, the decision's questions, the text model, the loop, its platform calls. |

- **Pages are this area's; the rest of the screen is the desktop server's.** The module docs and
  the charter's "Your computer" (`guidance.md`) send web pages here (a page's upload, download and
  dialog included) and the browser's own chrome, the system file picker and other apps to the
  image's `computer-use-linux` MCP tools, when the computer has them.
- **One session, in the agent's process.** Refs from `page.ariaSnapshot({ mode: 'ai' })` resolve
  (`page.getByRef`) only on the connection that took the snapshot, so the session is kept for as
  long as the agent runs, reconnecting if the browser restarts. Scripts run in processes of their
  own, so their steps go to it over the relay, behind its capability, with the script's
  traceparent: the `browser.step` span joins the script's trace. Steps run one at a time, so two
  scripts never take each other's events, dialog or tab. A step whose tab closed goes on in
  another (or a new one); a dropped connection is made again on the next step.
- **Every step waits and looks again.** An action fails after 5 s rather than Playwright's 30, with
  the page as it is now in its error; after it, the page's load and a short quiet network, and a
  tab the action opened becomes current. The result is the new snapshot (cut at 12000 characters,
  the whole one in `snapshots/`), the events since the last step (tabs opened and closed, downloads
  saved, dialogs), and an open dialog, which holds every other step until `answerDialog` (unless
  someone else answered it: the browser says so, and a page that runs a probe has none open).
  Titles and a prompt's default are wrapped as untrusted too. `type` replaces a field's value like
  `fill`, key by key, the agent's `typingKeyDelayMs` setting apart (read at each `type`, so "type
  faster" holds from the next field; the step's span records it as `browser.key_delay_ms`).
- **Downloads** are the browser's own (`Browser.setDownloadBehavior`): Playwright doesn't take
  them over in a browser it attached to. Each lands in the run state's `downloads/`.
- **One driver at a time.** Every step first checks `driver.ts`: while the owner has taken over
  the screen (`$HOME/state/screen-driver`) or the CAPTCHA solver holds its lease, the step refuses.
  `withPage` is a `page` step first, so it is refused the same way before it connects. A step
  that waited behind others checks again when its turn comes. The relay keeps a browser step's
  request open past Bun's idle timeout, since a step may wait and run for longer.
  Desktop tool calls are held the same way, at the Pi session's `tool_call` gate
  (`behavior/agent/pi/index.ts`, `behavior/agent/computer.ts`): denied as `blocked_owner_control` or `blocked_solver`, and
  refused when who drives can't be read. Their spans also say who drove when a call ended
  (`computer.driver_end`) and whether the process was stopped mid-call (`computer.paused`: the event loop stood still
  over 5 s, so a shorter stop goes unseen and a long stall counts).
  A take-over pauses only this computer use: the rest of the agent keeps running, a refused
  step records its drive (`capabilities/screen`), and every hand-back wakes the agent once, saying
  whether its steps were refused and whether it had asked for the take-over, to look again and
  carry on if it has something to do there. Anything else the agent runs (a Bash `xdotool`) is stopped at its display by the
  image's display gate (`nix/macro-box`).
- **The agent's tab is the one on its screen.** Every step (and every `withPage` attach) first
  brings the session's current tab to the front, so the owner watching the screen sees, and can
  take over, the page the agent works in, never Chrome's first tab with the work in a tab behind.
- **`withPage` is the only way to Playwright.** It hands `run` the session's current tab over a
  connection of the script's own, disconnects after, and returns what `run` returned as untrusted
  JSON. Attaching checks who drives itself, and while `run` runs who drives is checked every
  second: the owner taking over, the solver starting, or 60 s on a timer of its own fails it at
  once and closes the connection under it. A
  dialog the page shows ends it too (that connection never answers one), and the session holds
  the dialog for `answerDialog`.
- **A busy browser isn't restarted under the agent.** The image restarts the browser when the
  residential proxy Macro leases the agent changes; off a residential IP that is at once (the old
  one no longer works), but from direct to a residential IP it waits until the browser is quiet.
  `busy.ts` marks it: each step (in the agent's process), each `withPage` run (in the script's
  process) and each CAPTCHA solve holds a file of its own in `MUPPET_BROWSER_BUSY_DIRECTORY`
  (`/run/macro-agent/browser-busy` on a computer; unset, nothing is marked), touched every 30 s
  while it runs and left 20 s after it ends, so the gaps between one job's steps aren't quiet. The
  image counts a file older than two minutes as stale and switches anyway after 30 minutes of
  busy (`nix/macro-box/AGENTS.md`). A marker that can't be written never fails a step; it is
  logged to the `browser` log stream.
- **A script's files stay its own.** The agent's process writes screenshots and reads uploads for
  scripts that are sandboxed, so a step's paths must be under the workspace or the browser's own
  directories, where they really are: `files.ts` opens each file without following a link at its
  end and without blocking, refuses what isn't a plain file or is hard-linked, then checks the
  opened file's real path (`/proc/self/fd`), and makes no directory or file through a link that
  leads out. An upload is sent as bytes, so at most 50 MB. The `browser-devtools` guard (`agent/guards/browser.ts`) refuses a script that connects
  to the browser itself (`connectOverCDP`, puppeteer, the DevTools port, the capability's own
  `attach`, the CAPTCHA solver's page), the same in the agent's own `capabilities/`, a shell
  command that names this browser's address or variable, and any write of its address. Reading
  or editing other code that mentions it, and a project's own browser, are fine. It stops a reflex, not a
  determined script: the DevTools port is on loopback, which a script's process can reach. Closing
  that needs the scripts in a network namespace of their own or a Chromium attached by pipe.
- **Secrets a page shows are masked** (`behavior/redaction`) before the model sees them: the
  snapshot (masked before it is cut or written to `snapshots/`), text, titles, URLs, a dialog, the
  events and what `withPage` returns. Only the words are masked, never the page, so a ref still
  acts on the real element. The `browser.step` and `browser.with_page` spans count them
  (`browser.secrets_masked`). A screenshot blacks out secret fields (`shot.ts`) but not secret
  words: an image of a token is a known gap. A whole-screen capture masks the secret fields of
  every frame of every open tab, since the display may show any of them, and refuses when one
  can't be masked; other programs' windows on the display are not masked.
- **A secret never passes through the agent:** `copySecret` puts it on the display's clipboard,
  `pasteInto` focuses the field and sends Chromium's `paste` editing command, which reads that
  clipboard. Typing a password with `fill` is what the docs tell it never to do. While the secret
  is on the clipboard it is marked (`$HOME/state/shared/clipboard-secrets`, with when its time is up), and the harness keeps
  the clipboard from a person driving the screen meanwhile.
- **Storing a token a page shows:** `saveToVault` sends only the element's ref; the agent's process
  reads the field (`session.read`, in turn with the steps and checked against who drives) and
  stores it through the secrets area (`storeSecret`), and the script gets back the item. Its
  `browser.save_to_vault` span has the field and the item's id, never the value.
- **Spans** carry the step's kind, the host, the network the browser runs on (`browser.exit`:
  `residential` or `direct`, from the image's snapshot, `exit.ts`; absent off a computer), who drove the screen (`agent`, `owner`, `solver`), the
  outcome (`ok`, `blocked_owner_control`, `blocked_solver`, `unavailable` when the browser never
  answered, `error`), whether a dialog is open and how many events came, as `computer.*` and
  `browser.*` attributes shared with the desktop server's `desktop.action` spans
  (`behavior/agent/computer.ts`): never page text, typed text, a target, a path or query, which can
  carry tokens, or who took over.
- **On a call, a share shows this browser** (the calls area's `share_screen`, which opens its page
  with muppet's `withTab` outside the session): what it is signed in to is visible to everyone on
  the call. Passwords are pasted, never shown, and the share refuses or stops on a page its policy
  blocks (mail, passwords, billing, login and key pages, private hosts).
- **Searches don't go through a search engine's page.** `searchWeb` asks Macro's search service
  (`macro.web.search`, cognition's `POST /web/search`, Tavily) as the agent's own account and
  returns title, URL and snippet per result; its `browser.search_web` span has the result count,
  never the query. `invalid` (browse.ts) refuses `open` of Google's, Bing's and DuckDuckGo's own
  search pages (`searchEnginePage`), which show a browser on a shared or datacenter address a
  reCAPTCHA within seconds; Google's other hosts open.
- **Two speeds.** The wake's model plans; `runSubgoal` runs a subgoal in a fast inner loop (`fast/loop.ts`):
  an `observe` step (one `ariaSnapshot({ mode: 'ai', boxes: true })`, kept to the controls in the
  viewport, with password and one-time-code fields marked from their `type`/`autocomplete`; text
  and a human check count only in the viewport too, a bare text line by its nearest boxed
  ancestor) → one
  Jev decision cycle → an `act` step on the observed ref → the next observation, returned by the
  same step. Jev only answers yes/no, so a cycle asks one question per operation the page allows
  (CLICK, TYPE_TEXT, SELECT, SCROLL_UP/DOWN, WAIT, DONE, BLOCKED) and, speculatively, one per
  candidate of each targeted operation (capped at 48 clicks, 16 fields, 24 select options; a long
  option label is cut so its question stays within Jev's 500 characters), all in
  one `POST /decisions/batch` (cognition, `jev_classifier_core::batch_decisions`: requests of 32 in
  parallel under one 8 s deadline, admitted and metered per request) through
  `macro.ai.decideInBatches`, as the agent's own account. A head picks its highest probability.
  A pick at 0.6 or more is taken whatever its lead (Jev answers each question on its own, so
  several right next steps can all score high); one under 0.6 needs 0.35 and a 0.1 lead over the
  next, or the loop hands back as `unsure`. A checkbox, radio or switch the snapshot leaves bare
  reads as `unchecked`.
- **TYPE_TEXT's value** comes from a single tool-free Pi call on the `quick`
  role. The loop validates the answer as `{"text": string | null}`. For three
  kinds of field the session tells from
  their attributes (`type`, `autocomplete`, `inputmode`) and the loop also from their names: an
  email field gets the agent's own address (`myEmailAddress`) unless the goal names one; a
  one-time-code field waits up to 2 minutes for mail that reached the agent's own mailbox after
  the subgoal started (every page of the listing down to the mail that was already there), reads
  the code off it locally, never through a model (`codeIn`: the code-shaped token a label such as
  "code" or "verification" comes shortly before, or the only one; 4 to 8 digits, or two dashed
  groups of capitals and digits such as `TVA-DEW`), and types it key by key, for codes split over
  one box per character: `typingKeyDelayMs` apart, but never under 40 ms, since each key moves focus. A code once entered is never given again, so a second code field waits
  for its own email; one a stale step didn't type is offered again. A password field hands back
  (`secret_field`) for `pasteInto`, and so does DONE while a password field in view is still
  empty (the decision model has called a sign-up done after the name and email). `pasteInto`
  checks the field grew (read again 300 ms later, for pages that set it in their own paste
  handler; a field gone by then took it) and fails `nothing_pasted:` when it didn't: a clipboard
  past its one paste or 20 seconds pastes nothing, silently, and some pages refuse pastes into a
  confirmation field. A code is never repeated in `steps`, to Jev, or in the final
  `page`, whose snapshot shows a placeholder for it. The mailbox is opened as the subgoal starts,
  but only an email or code field waits on it: if it can't be read, that field hands back
  (`no_mailbox`) and other work isn't held up.
- **It hands back** on DONE (the wake's model checks the page), BLOCKED, unsure, 3 actions in a row that
  changed nothing, a text model that failed (`text_failed`), a human check the solver couldn't clear (the loop calls `solveCaptcha` itself, once per subgoal: on `solved`, `injected` or `noChallenge` it observes again and carries on, so the page's own Continue is Jev's next pick; it never steps while the solver holds the browser), a value the goal doesn't give, no code in the mailbox (`no_code`),
  a dialog, 2 refused actions in a row, or the step limit (25). Model output only picks among
  observed operations and refs, or becomes a field's value: never a selector, coordinate or code.
  When the final snapshot fails (the owner took the screen), the outcome keeps its steps and
  `page` is `{ unavailable }`.
- **Freshness.** An `act` refuses with `stale:` when the tab's URL changed or the ref is no longer
  the element (role and name) it was decided on; the loop observes and decides again. Playwright's
  own checks refuse a hidden, disabled or covered element. After an action it waits only for a
  navigation's DOM and two frames (a combobox's suggestions up to 400 ms), not network quiet.
  Never call a locator's own `ariaSnapshot` here: it replaces the page's refs.
- **Spans:** `browser.subgoal` (reason, steps, decisions, questions, text calls) and a
  `browser.fast_step` per cycle (operation, target ref and role, probabilities and margins,
  decide/text/act ms, outcome, and why a decision went unanswered); the SDK's decision request carries the step's trace.
- **Regression check:** the bake-off rig that chose this design (snapshot + refs over the
  connect-per-step baseline, agent-browser and Playwright MCP) reruns its tasks against a
  candidate; see the Macro spec "Spec: Browser v2 (bake-off results)".

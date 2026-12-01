# Browser: the agent's own

The computer's Chromium, which the image runs as the `macro-agent-browser` service on the agent's
display (`:1`, the one computer use drives and a call's share shows), with a profile that keeps
what the agent signs in to. DevTools at `MUPPET_BROWSER_CDP_URL` (the image sets
`http://127.0.0.1:9223`, loopback only; startup defaults to that when it is unset).

| File         | What it holds                                                                                   |
| ------------ | ----------------------------------------------------------------------------------------------- |
| `config.ts`  | The endpoint (from startup) and the screenshots directory.                                      |
| `browse.ts`  | The steps over muppet's `Tab`, each a `browser.step` span, refused while someone else drives. Pure. |
| `context.ts` | The real port: muppet's `withTab` on the endpoint, and the driver files.                        |
| `driver.ts`  | Who drives the screen: the agent, its owner (the harness's take-over file), or the CAPTCHA solver. |
| `index.ts`   | `openPage`, `readPage`, `clickOn`, `typeInto`, `pasteInto`, `pressKey`, `screenshotPage`.       |

- **Each step connects, works in the newest tab of the default context, and disconnects.** For
  anything the steps don't cover, a script drives the same browser with Playwright's
  `connectOverCDP` (the module's docs).
- **Pages are this area's; the rest of the screen is the desktop server's.** The module docs and
  the charter's "Your computer" (`guidance.md`) send web pages here (a page's upload, download or
  dialog through Playwright on the same browser) and the browser's own chrome, the system file
  picker and other apps to the image's `computer-use-linux` MCP tools, when the computer has them.
- **One driver at a time.** Every step first checks `driver.ts`: while the owner has taken over
  the screen (`$HOME/state/screen-driver`) or the CAPTCHA solver holds its lease, the step refuses.
  Desktop tool calls are held the same way, in the session's `PreToolUse` hook
  (`behavior/agent/computer.ts`): denied as `blocked_owner_control` or `blocked_solver`, and
  refused when who drives can't be read. Their spans also say who drove when a call ended
  (`computer.driver_end`) and whether a take-over froze the agent mid-call (`computer.paused`:
  the event loop stood still over 5 s, so a shorter freeze goes unseen and a long stall counts).
- **A secret never passes through the agent:** `copySecret` puts it on the display's clipboard,
  `pasteInto` focuses the field and sends Chromium's `paste` editing command, which reads that
  clipboard. Typing a password with `typeInto` is what the docs tell it never to do.
- **Spans** carry the step's kind, the host, who drove the screen (`agent`, `owner`, `solver`) and
  the outcome (`ok`, `blocked_owner_control`, `blocked_solver`, `unavailable` when the browser never
  answered, `error`), as `computer.*` attributes shared with the desktop server's `desktop.action`
  spans (`behavior/agent/computer.ts`): never page text, typed text, selectors, a path or query,
  which can carry tokens, or who took over.
- **On a call, a share shows this browser** (the calls area's `share_screen`): what it is signed
  in to is visible to everyone on the call. Passwords are pasted, never shown.

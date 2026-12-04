# Agent computer screen

Watching an agent teammate's computer, and taking over its desktop. The
viewer is `apps/web/src/features/agent-screen/`; the server side is the
agent harness's screen socket.

## Route and splits

- The route is `/app/screen/<harnessId>`, the split content id `agent-screen`
  with param `harnessId`. A pop-out adds `continueDriving=true`, which takes
  over the lease the old view left; it is never written to a shared link.
- The view is keyed on the harness id: switching computers remounts it.
- Desktop shows it as a split beside the conversation, with Pop out in the
  header. The pop-out is a wide dialog (`popoverSplit(…, { wide: true })`)
  with the status pill and title in the view itself and the picture at 16:9.
  Phones show the full-screen layout (`views/mobile/`).

## Entry points

The buttons below appear only when the harness list gives the viewer access
other than `none` to an agent teammate's computer. The DM **Screen** button and
the member card's **View screen** also need `enable-agent-teammates`, and stay
hidden while the flag is loading:

- **Agent DM header:** a **Screen** button, grouped with Call in the
  "Conversation actions" group on desktop, and its own header island on touch.
- **Member card:** **View screen** on the agent teammate's user card.
- **Settings → Computers:** the computer's row and its actions menu open the
  screen (in place when already in a split).

A screen link in an agent's chat message is different: it doesn't depend on
the harness list.

- **A screen link in an agent's chat message** (`/app/screen/<harnessId>`)
  reads as a chip, "Dee's screen", or "A computer's screen" when the harness
  isn't in the viewer's list (the viewer then shows what the person may see).
  It opens the screen to watch beside the current split; its query (such as
  `mode=drive`) is dropped, so Take over stays the viewer's own action.
- **Which links count:** those the app opens as its own
  (`parseInternalAppLink`): this origin, and the native app's own Macro hosts
  when running inside it. A link on any other site, or a malformed id, stays a
  plain link (`screen-reference.ts`, `screen-chip.tsx`).

## Watching

- The status pill says Connecting, Waking (a hibernated computer), Live,
  Reconnecting, Asleep (Turn on, for managers) or Ended.
- Reconnecting keeps the dropped connection's last picture, greyed out, until
  the new one is live, and says "Showing the last picture" only when there is
  one. After a connection that was steady drops, its first ten retries come
  at most 2 s apart (within a minute), then the usual backoff resumes at 4 s
  and gives up with **Try again** after three more.
- A computer with as many screens open as it allows (`tooManySockets` on the
  socket, or a 429 ticket with `too_many_screens`) ends the view with "Too
  many screens are open for this computer" and **Try again**; it is not
  retried on its own.
- A deleted computer (one a restored pane or `screen/<harnessId>` URL still
  names) ends the view with "This computer was deleted" and **Close**, which
  closes the pane. The harness list holds only computers the viewer may run,
  so a computer it never had still gets a ticket: a 404 means deleted, a 403
  the access message. Only a computer the list had and then dropped while the
  view is open ends as deleted without a ticket (closing its connection). At
  open, a list cached from before that lacks the computer is fetched again
  first, and the view shows Connecting meanwhile. It is not retried. Both
  ways record `computer.screen.outcome` `deleted` on `view.agent_screen`; the
  connection's own outcome is `deleted` or `ticket_notFound`.
- The ticket rate limit (a 429 with `too_many_tickets`, or with no code)
  shows "Reconnecting is paused for a minute", retries once after the
  minute, and if still limited ends with **Try again**.
- Once the view has ended (stopped, refused, gone), or while the computer is
  asleep or starting, only the overlay's own action shows: no Take over.
- Asleep, the view checks every 10 s for two minutes, then once a minute,
  while the tab is shown (and at once when it is shown again) and connects on its own once someone turns the
  computer on. A final end or asleep clears any "Reconnecting…" notice.
- **Turn on** says "Turning {name}'s computer on…" at once and keeps saying it
  through the boot: for up to two minutes, a screen that isn't up yet
  (`tunnelFailed`, `sourceUnavailable`, "off", a dropped socket) is retried
  after 2, 4, then every 5 s (about 25 tickets), without a reconnect error.
  Other errors and final ends stand. If no picture came by then, the view
  ends with "{name}'s computer didn't come back" and **Try again**, which
  starts an ordinary connect. A wake the server reports (Waking) gets the
  same ride-out.
- Members watch only: Take over is disabled with a lock and "Only owners and
  admins can take over". Owners and admins connect with a drive ticket.
- **Status line:** while live and nobody drives, one short line at the foot
  of the picture says what the agent is doing ("Solving the CAPTCHA…"), in
  the server's words (the screen socket's `state.activity`), cut with an
  ellipsis; a pulsing green dot while it works, a still grey one when idle
  ("Idle", or what is next). On a phone it is the line under the picture.
  While someone drives the driving pill speaks instead. The same line shows
  as the chip in the agent's DM header while it runs (first from the team's
  agents list, then from the gateway's `team_agent_activity` push; a list
  refetch never replaces a newer pushed line). The chip has a fixed width,
  cut with an ellipsis, and drops to its dot, with the line as its tooltip,
  in a narrow header. On touch, where the header has no chip, the line sits
  under the agent's name in the title.
- **Listening:** while the agent runs a listening session (it hears its
  computer's sound), a "Listening" badge with a microphone sits at the top
  left of the picture, whoever drives; the DM header chip and the phone's
  status line show a red microphone and "Listening · <line>", and the
  teammate sidebar's head reads "Online · Listening". It comes with the
  status line (`state.activity.listeningUntil`, `TeamAgentActivity.listeningUntil`)
  and goes away by itself at that time, or when the session ends.
- A hidden tab says so to the server (a heartbeat). After two minutes hidden
  the socket is closed ("Closed while this tab was hidden"), and it reconnects
  as soon as the tab is shown again.

## Taking over

1. Click **Take over** (owners and admins), or click, tap or type on the
   picture while nobody drives: a prompt over the picture asks "Take
   control? This stops {name} from using the computer." with **Take
   control** and **Cancel** (Esc). The click, tap or key that opened it never
   reaches the computer; a tap waits out the double-tap zoom first, and a
   drag (pan) or someone else driving asks nothing. Members, who can't take
   over, get no prompt. The header pill turns amber:
   "You're driving". An amber frame goes round the picture, and a one-line
   pill over it says "You're driving · {name} waits to use the computer" (the
   agent keeps running; only its computer use waits; the phone's line says
   just "You're driving"), with the hand-back hints, which shorten and then
   drop as the split narrows. Watchers see "{name} waits to use the
   computer". Where the agent couldn't be paused, Take over is refused
   with "Couldn't pause the agent on this computer…" and stays enabled.
2. Keys go to the computer while the hidden keyboard field has focus
   (`data-owns-keyboard`: app hotkeys stand down). After a Take over on
   desktop the field is focused. Click the picture to focus it again.
3. **Hold Esc** for a second, or select **Hand back** and confirm, to give
   control back. **Ctrl+Alt+Shift** (Control+Option+Shift on a Mac)
   leaves the keyboard without handing back. The hand-back names its drive
   (`leaseId`), so a tab that missed a newer drive of the same person's can't
   end it: the harness answers `staleHandBack`, which the viewer takes as
   already done (no banner).
4. Paste with Ctrl+V or Cmd+V: the text goes onto the computer's clipboard,
   then pastes. Text outside Western European characters is refused with a
   notice; type it instead. Only the driver's socket gets the computer's
   clipboard; watchers never do.
5. Copy with Ctrl+C or Cmd+C (or cut with X): the computer copies, and what
   its clipboard holds within 2 s of that press is written to this
   computer's clipboard (a `ClipboardItem` made inside the key press, filled
   when the text arrives). Nothing else the computer copies reaches it, and
   nothing does while a vault secret is on the computer's clipboard (the
   agent's secrets capability marks it; the harness drops the clipboard
   meanwhile, and fails closed if it can't check).
6. **Stop watching** closes the stream (handing back first when driving) and
   shows "You stopped watching" with **View screen again**.

When a drive ends without the driver letting go (the lease lapsed for lack of
input, someone else took over, or the agent couldn't stay paused and has the
computer back), a banner says "You're no longer driving" and why, with
**Take over again**, and keys stay swallowed until the person acts on it.
A dropped connection while driving says "Connection lost while you were
driving. Reconnecting…" and wins the same drive back.

On a phone the viewer is full screen: the dock and the New button stand
down while it shows. It opens at fit, the whole picture across the phone's
width, and stays there through take-overs and resizes until the person
zooms or pans.

One tab can show a computer twice, in the teammate sidebar's Computer pane
and in the screen's own split, each on its own connection. A view whose
other view in the same tab drives says "You're driving" with **Take over
here**, never "in another tab"; opening the screen from the sidebar while
driving there moves the drive to the screen.

## Testing without a computer

The views and the session are tested with fake transports (vitest, jsdom):
`views/agent-screen.test.tsx` drives both layouts through drops, lapses and
take-overs; `transports/vnc-frame/novnc-clipboard.test.ts` runs the real
noVNC against a scripted RFB server. The layouts have a backend-free browser
regression over a stand-in transport (desktop split at 600 and 380 px, phone,
light and dark), plus the real agent DM top bar (`ChannelDetailTopBar`) over
stubbed channel and team queries, where the Offline chip drops to its dot
before the agent's name truncates, the status line on each layout and as the
DM header chip after the tabs, cut before the title as the header narrows
(`?activity=` and `?agent=` in the fixtures; `?teammate` adds the teammate
sidebar's toggle, its own button right of Call), and an agent's chat reply whose screen
links read as chips (`chat.html`): `just test-agent-screen-browser` from
`apps/web`; `AGENT_SCREEN_SHOTS_DIR=<dir>` keeps a PNG of each state. The Browser
Tests job of `Main Tests` runs it after a merge that changes the viewer, that
top bar, or a module the fixture stubs; run it locally before you push such a
change. The telemetry fixture runs the sandboxed viewer
against a scripted WebSocket to verify that canceling and retrying keeps
the same journey, and that the first frame summary waits for pixels.
For live trace lookup, see [VNC viewer attempts](observability.md#vnc-viewer-attempts).

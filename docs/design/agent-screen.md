# Agent screens: watch and take over an agent teammate's desktop

An agent teammate works on its own Macro computer, on a virtual desktop it drives
with computer use and its browser. This feature lets the people on its team watch
that desktop live from Macro, and lets team owners and admins take it over with
keyboard and mouse, for example to type a sign-in code, then hand it back.

## What a person sees

- **Entry points:** "View screen" on the agent's member card, a Screen button in
  the header of a DM with the agent, and "View screen" on the computer's row in
  Settings > Machines. All open the same viewer as a split next to the current
  view (full screen on a phone); `/app/screen/<harnessId>` links to it directly.
- **Watching:** the live desktop, its state (connecting, live, reconnecting,
  waking, off, ended) and who is driving. There are no technical details in the
  viewer.
- **Status line:** a short present-tense line under the viewer, and in the
  header of a 1:1 DM with the agent, saying what it is doing ("Solving the
  CAPTCHA…"), or that it is idle.
- **Taking over:** owners and admins see Take over. While they drive, the
  viewer owns the keyboard (Macro's own shortcuts stay quiet), the agent
  stops using the computer, and every viewer sees "<name> is driving". Confirming Hand back
  or holding Esc releases control. Stop watching closes the view and hands
  back first.
- **Phones:** pinch and pan move only the local view; one finger can view, touch
  (tap = click, drag) or scroll; a key bar with a text field types into the
  desktop, including IME text.

## How it works

```
browser (noVNC in a sandboxed frame)
   │  WSS: RFB bytes + JSON control
agent harness ── tickets, one driver lease, RFB input gate, audit rows, agent hold
   │  Fleet::exec("socat … TCP:127.0.0.1:5901") over the host agent and vsock
guest: Xvnc on 127.0.0.1:5901 (the agent's display :1)
```

- **Transport:** the guest already runs TigerVNC's Xvnc for the agent's display,
  listening on loopback only, with no password. Nothing new listens on the
  guest. The harness reaches it through the computer fleet's existing exec path,
  running `socat` in the guest, so the same code works on Firecracker and on
  local Docker computers. VNC was chosen for the first version after comparing
  it with an H.264 stream over WebSocket and WebRTC on the same desktop: it has
  the lowest latency, pixel-exact text, works in every browser, and needs no
  encoder in the guest.
- **Tickets:** `POST /computers/{harness_id}/screen/tickets` returns a
  single-use ticket, valid for 60 seconds and stored hashed, bound to the person,
  the computer and the mode (view or drive). `GET
  /computers/{harness_id}/screen/ws?ticket=…` redeems it. Watching needs the
  harness `View` permission (every member of the computer's team); driving needs
  `Manage` (team owners and admins). Programs (agent and routine runs) and agent
  accounts are refused: a screen is a person's view.
- **Input gate:** the harness parses both halves of RFB. Unless the socket
  holds an unexpired driver lease, it drops key, pointer and clipboard messages
  from the viewer, so a viewer can't send input even with a modified client,
  and the guest's clipboard (what the agent copies or the driver pastes) never
  reaches it. To follow Xvnc's stream without decoding pixels, a viewer may
  only ask for Raw, CopyRect and ZRLE (plus pseudo-encodings that carry no
  pixel data); Xvnc doesn't send the primary selection at all.
- **One driver:** a lease row per computer, taken by a guarded upsert, so two
  people taking over at once never both hold the lease. Each socket learns
  whether it is the one driving from the lease changes' Postgres
  notification, and drops input past its lease's expiry on its own clock. A
  lease that ends early (a hand-back from the driver's other tab) is seen only once that notification arrives and the socket's loop
  gets to it, so until then the former driver's input can still reach the
  guest, even after someone else took over. For raw input that is the
  notification's delay, milliseconds normally. A typed input already being
  written to the guest is not stopped: its write may take up to 10 seconds,
  never past the lease's own expiry. The first typed input of a socket,
  whose injector connects meanwhile, reads the lease again once connected
  and goes in only while that drive is still the socket's. The lease lapses two minutes
  after the driver's last input or when their access is revoked. Every take-over is an audit row, ended by hand
  back or lapse.
- **Pausing the agent's computer use:** before a take-over counts, the
  harness writes the drive into the agent's home (`state/screen-drive.json`,
  `state/screen-driver`). When it can't, Take over is refused with
  `agentNotPausable`. The agent is never frozen: its runtime refuses its own
  computer use while a person drives, and whatever else it runs (a Bash
  `xdotool`) is stopped at its display: a gate of its own user is the only
  thing on the agent's X socket and turns input requests into no-ops while
  the harness's driver file (`/run/macro-agent-screen/driver`, out of the
  agent's view, written before the records and removed on the hand-back)
  exists. That gate is the enforcement; nothing freezes the agent. It gets
  the take-over and hand-back as replayable events (`computer.controlTaken`, `computer.controlReturned`);
  replies, calls, mail and jobs keep running, and only the brain routes that
  drive the computer (CAPTCHA solving and its model) are held while a person
  drives (woken by a Postgres notification when the lease ends, bounded,
  then 503 with Retry-After; at once on a harness shutdown). Every hand-back
  wakes it once to say control is back: whether a step was refused during the
  drive, and whether it had asked for the take-over (a human check it
  couldn't clear); it may have nothing to do. The take-over wakes nothing. The
  agent's main loop (requests its runtime marks `x-macro-agent-loop: main`
  that offer tools) also gets a notice on take-over and on hand-back (which
  can carry a note from the wire protocol), each claimed by one request at a
  time and kept until a finished answer was handed whole to the agent's
  connection (a notice can be delivered twice; it carries the same id each
  time). An agent on its owner's own Claude plan calls Anthropic directly,
  so it never gets the notices; it still reads the drive files.
- **Robustness:** sockets are capped per person and per computer, tickets are
  rate limited, a slow viewer can't stall the socket, a sleeping computer is
  woken first, an open screen keeps the computer from hibernating (one
  opened while memory relief is already suspending it sees the computer go
  off, and opening it again wakes it), and the
  guest's `socat` is ended when its session ends. A socket whose viewer hasn't
  said its tab is visible (a `visibility` message the viewer repeats) or
  driven for 10 minutes, or 2 minutes after its tab was hidden, ends as
  `idle`, so a forgotten tab stops keeping the computer awake and a forgotten
  take-over hands back. Viewers see who drives by name, never by user id.
- **Status line:** the agent composes it only while someone watches: it
  `POST`s `/brain/status` `{line, kind}` with its own API key (behind the
  agent teammates rollout, not held while a person drives; `line: null`
  writes nothing) and learns `{watched, screen,
  dm}`, where `screen` is an open socket on its computer and `dm` someone other
  than the agent tracking one of its 1:1 DMs in the connection gateway. A
  changed line is stored once per agent (`team_agent_activity`, in
  `crates/team_agents`), whose `pg_notify` reaches every replica's screen
  sockets: each `state` carries `activity: {line, kind, at} | null`, sent
  again when it changes (and re-read after the listener reconnects). The same report pushes `team_agent_activity`
  (`{team_agent_id, channel_id, activity}`) to the people viewing each 1:1
  DM, and the team agents REST listing carries the last line for first paint.
  The report, the relay on each replica and each socket's re-send are one
  trace. Spans record ids, counts and outcomes, never the line.
- **Isolation in the browser:** noVNC runs in a sandboxed `srcdoc` frame without
  same-origin access, with a strict content security policy, so a bug in the
  decoder can't reach the Macro origin. Bytes cross on a message port, and the
  frame may only send the RFB messages a viewer needs.

## Proposed: the browser's DevTools gate

The display gate stops X input, but the agent's Chromium also takes input
over DevTools (`127.0.0.1:9223`), which the agent's group can reach: a Bash
Playwright `page.click` sends `Input.dispatchMouseEvent` and lands on the page
the driver is using. The runtime's browser guard denies such scripts, but it
says itself that it stops a reflex, not someone determined.

- **Gate:** Chromium's DevTools move to `127.0.0.1:9224`, which the firewall
  closes to group `macro-agent` like `:9222`. `macro-agent-cdpgate`
  (`files/macro-agent-cdpgate.py`, Python standard library, run as the display
  gate's user) listens on `:9223` and relays HTTP and WebSocket bytes. On the
  upgrade it drops `Sec-WebSocket-Extensions`, so frames stay uncompressed.
  While `/run/macro-agent-screen/driver` exists it answers each client text
  frame whose `method` starts with `Input.` itself with a DevTools error (same
  `id` and `sessionId`, message: a person is using this computer until they
  hand it back) and never forwards it. Every other method passes, so the
  agent can still read pages and take screenshots. It fails closed like the
  display gate and logs each change of state to the journal.
- **Not covered:** page script (`Runtime.evaluate` of `el.click()`) still runs;
  it is not input, and gating it would also stop reading pages. The runtime
  already refuses its own browser steps during a drive.
- **Clipboard stays open:** the driver's own copy in the agent's Chromium is
  that client's `SetSelectionOwner` through the display gate, so gating the
  clipboard would break the driver's copy and paste.
- **Tests:** framing and the driver state in `checks.macro-box-agent-cdpgate`;
  in the VM test, during a drive, `macro-agent.service` stays active and
  unfrozen, `Input.dispatchMouseEvent` over `:9223` is refused, and
  `Runtime.evaluate` and `Page.captureScreenshot` still answer.

## Not in this version

- The tab-only and desktop-in-calls sharing paths, and the H.264 stream and
  WebRTC transports. They exist as follow-up work.
- Video recording of take-overs; only audit rows are kept.
- A "Watch my screen" chip the agent posts in a conversation.

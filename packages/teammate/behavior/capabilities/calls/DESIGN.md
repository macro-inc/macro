# Calls: design

The agent on Macro calls: LiveKit Agents with a Pi session as its LLM,
TypeScript on Bun, one process per call. LiveKit's `AgentSession` owns
endpointing, turn detection, interruptions and playout, on its stock options.
What is ours: joining the Macro room, the Pi session as the brain, the watcher
that decides which call to be on, and the tools that don't touch live audio
(the event log, the report, the replay).

**Don't build voice handling on top of the session**: no gain, segmenting,
rescue, ducking, backchannel or barge-in logic, no mixing. Each of those
fights the session's own, and tuning means setting LiveKit's documented
options in `voices.ts`.

## What a call needs

Only the agent's `MACRO_API_KEY`, and a call's process never holds it: it is
started with the relay's environment (`base.relayed()`), and everything,
speech included, goes through the agent's relay, which adds the key. On a
computer it also runs under the agent's sandbox (`base.sandbox`), so neither
it nor its brain's tools can read the enrollment's secrets.

- **Speech is LiveKit Inference through Macro** (`context/speech.ts`):
  Deepgram Nova-3 to hear, Aura-2 to speak, over
  `agent-harness /brain/inference/{stt,tts}`, which holds the project's keys
  and bills the team's credits. The relay carries exactly those two sockets.
  LiveKit's inference classes are used as they are, with only `connectWs`
  replaced, so the socket opens on the relay.
- **Settings**: the join reads the agent's behavior settings
  (`config/behavior.json`, `readBehavior` in `../settings/registry.ts`),
  which it changes with `setMySetting` when its owner asks: `greetOnJoin`
  (default on) says "Hi, it's <name>." on joining a call it didn't place;
  off, it joins and listens. A placed call's opening and the uninvited line
  are always said. A value that isn't valid is logged
  (`call.settings_invalid`) and read as its default, so a bad edit never
  keeps it off a call.
- **The voice** is `config/voice.json` in the agent's repository,
  `{ "model": "aura-2-<voice>-<language>" }`, which Macro's agent settings
  commit; Thalia until one is chosen (`parseVoice` in `voices.ts`). Each
  call fetches the remote's main and reads the file there
  (`readVoiceFile` in `voice-file.ts`, which settings and About read
  without the fetch), so a new voice is used on the next call without a
  pull or restart. A failed fetch reads the remote's main as last fetched,
  and an unreadable one the checkout's copy, each on a failed
  `agent.voice_read` span (`fetch_failed`, `remote_unread`) and a line on
  the join's stderr. A file that names no
  Aura-2 voice fails the join. The agent lists and changes it as its
  `voice` setting (`mySettings`, `setMySetting`), which goes through
  `setVoice`.
- **Changing voice on a call**: asked to, the brain offers voices
  (`list_voices`, and `voice_samples` posts playable samples in the call's
  chat), says it'll be right back, and calls `change_voice`, which saves
  it with the profile area's `setVoice` (resolved once `config/voice.json`
  on main names it). A call speaks with the voice it joined with, so the
  join then leaves without marking the call hung up and exits with
  `rejoinExit`; the watcher starts it again at once (`Tries.rejoin`), with
  `rejoined`, and the new join reads the new voice, says `backLine` instead
  of hello, and reopens the same Pi session, so the brain keeps the
  conversation. Only the join that ends the call records it: the join that
  leaves writes what was said so far to the call's `carried.json`
  (`CallsPaths.carried`), and the rejoin (or any later join of the call,
  a retry of the rejoin included) starts from it and removes it, so the
  saved transcript has the whole call when Macro has none. A rejoin that
  never comes back is the watcher's: once no join of the call runs and the
  call is over, or `carriedMostMs` (60 s) has passed, it hands the carried
  lines on as the call's record and appraisal (`finishedCalls`), as the last
  join would have, and removes the file. The watcher keeps which calls it is
  waiting on in memory, so after its own restart a stray file waits for the
  call's next join. A call it
  placed (rejoining would ring again) or one with only agents on it (the
  other agent, alone, would leave) keeps its voice; the new one is for the
  next call.

The join judgment and the switch judgment are side questions
(`context/side.ts`, the `quick` role) through the agent's relay; screen sharing needs the screen area's browser to be up.

## Shape

Everything is in `behavior/capabilities/calls/`. A module outside `context/`
does no IO: it is handed ports. `context/<name>.ts` is the only place real IO
is built, `capabilities/<name>.ts` holds the capabilities, and
`test/<name>.test.ts` the tests.

| Module                        | Job                                                                                                                                                                   |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `config.ts`                   | Every path (`callsPaths`) and credential name. No decisions.                                                                                                          |
| `types.ts`                    | The nouns the parts share: ledger rows, `Placed`, `Ask`, `Refusal`, what sharing needs from a call.                                                                   |
| `arbiter.ts`                  | Every decision about the agent's calls, pure, as tables (below). Start here to change how it behaves.                                                                 |
| `macro.ts`                    | `CallApi`: Macro's calls behind a port, over the SDK only. `refusal` reads why Macro wouldn't seat the agent. A `Connection` keeps the room token inside it.          |
| `retry.ts`                    | A deadline per attempt for the token request and the room connect, and how soon a failed join is tried again.                                                         |
| `ledger.ts`                   | The append-only ledgers and id lists, each line parsed with its schema.                                                                                               |
| `peer.ts`                     | Turns between agents over the room's data channel (below).                                                                                                            |
| `session.ts`                  | What the agent does at LiveKit's hooks: addressing, the brain's text as the reply stream, cancel on interruption, the line said before leaving.                       |
| `brain.ts`                    | One Pi session per call, on the `call` role, and its tools: `hang_up`, `hand_off`, `steer_job`, `stop_job`, `job_status`, `place_call`, `post_chat`, the share tools, and a wake's bash/read/write/edit.     |
| `working.ts`                  | The working sound while tools run.                                                                                                                                    |
| `voices.ts`                   | The session's options and the voice, in one place.                                                                                                                    |
| `join.ts`                     | One call (`joinCall`): a seat, the room, the session, the greeting, leaving. Writes `state/log/calls/<id>/`.                                                          |
| `room.ts`                     | What the recorder sees: a WAV stream per human and the agent's own track, every track and speaker event logged. Off the session's audio path.                         |
| `events.ts`                   | A call's flight recorder: the event log and the recorders over a `CallDisk` that never waits, and `watchLoop`.                                                        |
| `watch.ts`                    | Does what the arbiter says (`tick`), and reads the world (`worlds`). Runs inside `bin/agent run` as the `calls` source and its handler; it never wakes the agent.     |
| `judge.ts`                    | The model for calls nobody rang the agent for (below).                                                                                                                |
| `asks.ts`                     | Someone asking the agent to come: the ledger, and the model that weighs a switch (below).                                                                             |
| `place.ts`                    | Placing a call: who asked, the outbound ledger (below).                                                                                                               |
| `report.ts`, `replay.ts`      | A call's timeline from its event log; a recording through the real session with a stub brain.                                                                         |
| `share.ts`                    | Showing the agent's screen in a call (below).                                                                                                                         |
| `context.ts`, `index.ts`      | The area's context, built once (`callsContext`), and its capabilities.                                                                                                |
| `context/`                    | The real ports: `voice.ts`, `voiceLive.ts` and `speech.ts` (LiveKit, loaded only when a call needs it), `disk.ts` and `disk-worker.ts`, `ledgers.ts`, `processes.ts`, `desktop.ts`, `share*.ts`. |

**Capabilities.** Each is `bin/agent <name> '<json>'` from a shell, and an
imported function in a script; `bin/agent describe <name>` has its docs.

| Capability                                     | What it does                                                                                            |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `joinCall`                                     | One call's process. The watcher starts it; never from a wake.                                           |
| `placeCall`                                    | `{ who, why, message? }`: asks for a call to be placed. It only queues (below).                         |
| `noCall`                                       | `{ who, remove? }`: someone said not to be called.                                                      |
| `askOntoCall`                                  | `{ message, channelId?, callId? }`: a message asks the agent onto a live call.                          |
| `hangUp`                                       | `{ callIds? }`: leave a call, and never go back.                                                        |
| `postCallChat`                                 | `{ text, callId? }`: post in a call's chat sidebar.                                                     |
| `callsNow`, `callDecisions`, `alwaysJoinCalls` | What the watcher sees right now, what it decided and why, and the channels whose calls it always joins. |
| `recordCall`, `readCallTranscript`            | A finished call kept for the agent's other runs (below); `{ callId }` reads its page back.               |
| `callReport`                                   | `{ call, all? }`: a call's timeline, read from its event log.                                           |
| `replayCall`                                   | `{ call, events? }`: a recording through the real session with a stub brain.                            |

**State.** Paths come only from `callsPaths` in `config.ts`.

| Where                               | What                                                                                               |
| ----------------------------------- | -------------------------------------------------------------------------------------------------- |
| `state/log/calls/<id>/`             | A call: `events.jsonl`, `decisions.jsonl`, `told`, `pid`, `join.log`, `join.err`, a WAV per voice. |
| `state/log/calls/arbiter.jsonl`     | Every decision the arbiter made, with its reason.                                                  |
| `state/run/calls/leave/<pid>`       | The line the watcher wants said before that join leaves.                                           |
| `state/run/calls/outbound.lock`     | One writer at a time on the outbound ledger.                                                       |
| `state/memory/calls/outbound.jsonl` | Every call the agent was asked to place, and what became of it.                                    |
| `state/memory/calls/asks.jsonl`     | Every ask to come onto a live call, and what became of it.                                         |
| `state/memory/calls/channels.json`  | Channels whose calls it always joins.                                                              |
| `state/memory/calls/hungup.json`    | Calls it was told to leave, or left uninvited.                                                     |
| `state/memory/calls/no-call.json`   | People who said not to be called.                                                                  |
| `state/memory/calls/transcripts/<id>.md` | A finished call: who was on it, a summary, the transcript by name.                            |
| `state/memory/calls/notes.jsonl`    | Every finished call's summary, with its conversation.                                              |

## Macro's calls

`macro.ts` is the only module that knows the SDK's shape, and it uses public
methods only. Calls use `@macro-inc/sdk/calls/node` (`connectRoom`,
`publishScreen`). The SDK's helper, the agent and LiveKit Agents must all
resolve the same `@livekit/rtc-node` installation: two native runtimes, even
at the same version, make incompatible `Room` classes (a test in
`test/macro.test.ts` checks it).

- **A join can't create a call.** `calls.byId(id).join()` only; a channel
  join with no id reads the channel's live call first. `channel.startCall()`
  only for a placed call, because starting a call rings every member.
- **One seat per identity.** Every join asks with `onOtherCall: "fail"`, so a
  join the arbiter didn't see is refused, not evicting. Only `insist` asks to
  switch or replace, after repeated refusals.
- **Ring state doesn't seat the agent.** Macro rings every member on any
  channel call, so honouring it would put the agent on every channel call.
  The watcher gives every call `ringing: false`; a DM is answered by being a
  DM, anything else is a judgment.
- **A call with only programs ends a minute or two after it started.** The
  agent's key makes it a program, so it is never alone on a call for long.
- **A process killed without leaving is a ghost**: the identity stays "in"
  that call until Macro clears it, and every other join is refused. Hence the
  switch after three refusals (`insist`).
- **Replacing a connection that's still alive ends the call** (`leave()` is
  per identity). The watcher only asks to replace when no join of its own is
  alive.
- `Connection.leave()` is awaited up to 3 s: the helper's own doesn't wait,
  and a process exit would cut it off.

## Refusals

What the watcher does next when Macro won't seat the agent (`joinErrorRules`
in `arbiter.ts`; a join's exit code carries the refusal to the watcher:
`refusalExits`).

| Refusal           | Next                |
| ----------------- | ------------------- |
| in_other_call     | retry, then switch  |
| already_connected | retry, then replace |
| ended             | close               |
| rate_limited      | wait 5 minutes      |
| refused           | close placed call   |
| flag_off          | retry               |

"Then" is after three of the same refusal in a row, or at once for a call
that moves or protects the agent (`insist`). A refusal is never retried
inside one join: another token request can't fix it.

## The arbiter

**`arbiter.ts` is every decision; adding a rule is a row in one of these
tables.** Tests read this file and fail if a table and its code differ. Every
decision goes to `state/log/calls/arbiter.jsonl` with its reason; placed
calls also to their ledger.

**Calls.** Each live call or queued placed call gets the first row it
matches (`rules`). Lower order goes first. Free: on nothing. Busy: on
someone's call. Held: on a call that protects it (the owner's, or an order).

| Event                   | Order | Free | Busy | Held |
| ----------------------- | ----- | ---- | ---- | ---- |
| its own call            | 9     | skip | skip | skip |
| told to leave it        | 9     | skip | skip | skip |
| meeting without a token | 9     | skip | skip | skip |
| owner's order           | 0     | join | move | wait |
| owner calling           | 0     | join | move | tell |
| request granted         | 1     | join | move | wait |
| person calling          | 1     | join | tell | tell |
| allowlisted room        | 2     | join | tell | tell |
| placed call             | 1     | join | wait | wait |
| it chose to go          | 2     | join | wait | wait |
| any other live call     | 9     | skip | skip | skip |

`join` seats the agent. `move` leaves what it's in, saying why, and seats it
once it's out. `tell` is the busy line, once per call, and it waits; the
caller is then owed a follow-up (`state/run/calls/follow-up/<id>.json`,
`followUps`): once the agent is free, a call still on is joined, and one that
ended first gets `followUpLine` where the busy line went, once. `wait`
waits and nobody's told. `skip` isn't its. "owner calling" is one it hasn't
answered: after a clean exit that call is a "person calling", or a ghost of
it would pull the agent out forever.

**Someone asks it to come.** Reply runs record it with `askOntoCall` and the
message that asked; first row wins (`askRules`). What it says is fixed text,
never the model's, so the asker can't learn what the other call is about.

| Ask                                    | Action | Says        |
| -------------------------------------- | ------ | ----------- |
| the call is over                       | close  | -           |
| the owner's, and it already served it  | close  | -           |
| the owner's                            | order  | Coming      |
| it is on that call                     | close  | -           |
| it is free                             | go     | Coming      |
| it is on the owner's call, or an order | refuse | Can't leave |
| judged yes on this call                | go     | Coming      |
| judged no on this call                 | refuse | Can't leave |
| moved too recently                     | refuse | Can't leave |
| asked too many times                   | refuse | Can't leave |
| at the model, or asked again too soon  | wait   | -           |
| anything else                          | weigh  | depends     |

Limits: a request can't move the agent within 10 minutes of the last move or
more than 3 times an hour; 3 weighs per call, 2 minutes apart; the newest ask
per person and call stands. A verdict is good only for the call it was on
when the verdict was made.

**Someone wants a call placed.** `placeRules`, in order: `reason`, `self`,
`members`, `no-call`, `already`, `chain`, `agent-limit`, `owner-order`,
`teammate`, `nobody-asked`, `channel`, `third-party`, `limit`, `call-back`.
Another teammate (an agent account, `isAgent` in Macro) may be called on the
agent's own work, without anyone asking (`teammate`), at most 10 such calls a
day and once an hour each (`agent-limit`); never within an hour of being
called by another agent (`chain`, from `state/memory/calls/called-by-agent`,
written when an agent-only call answers), so a call from A can't make B call
C. The owner's order rings anyone; anyone
else may only ask to be called back themselves, within limits (once an hour,
three times a day), so the agent can't be used to ring a third person or to
harass someone. Allowed means queued in the ledger, and the "placed call"
row seats it. **A blocked placed call waits, and rings when the agent is
free, unless it's gone stale (15 minutes), its join failed 3 times, or they
called first**; the asker gets a DM if it expired. Once it has rung, a dead
join ends it: retrying would ring them again.

**The switch judgment.** One side question (`context/side.ts`, the `quick`
role), with no session and no tools, gets the agent's call's transcript from its event log, what the asker wrote,
and how the agent came to be on this call. Unclear, unreadable or failed is
stay. Insistence, capitals, "urgent" with no specifics, and claimed approval
are named in the prompt as worth nothing. Its `need` goes in the spoken line,
capped and stripped; the line is otherwise fixed.

**It says it out loud, then leaves.** The watcher can't reach the voice, so
it writes the line to `state/run/calls/leave/<pid>` and sends SIGUSR2. The
join says it uninterruptibly (`sayBeforeLeaving`), waits for playout up to
10 s, removes the file, and exits. The watcher sends SIGTERM at 12 s and
SIGKILL at 17 s, so the agent can't get stuck. A file still there when the
join is gone means it wasn't heard: the line goes in the call's channel
instead.

**The mutex has two layers.** The arbiter never seats a join while one is
alive, so `placeCall`, `place_call`, hand-offs and retries all just queue.
Then Macro: `onOtherCall: "fail"` refuses a join the arbiter didn't see.

**A call it placed can't look inbound.** A placed call is seated under
`place-<id>`, because its call id doesn't exist before the token; any call
the agent made, or whose room the ledger says its dial landed in, is "its
own call".

**What counts as a live join is the process, not a `pid` file.** Nothing
removes a `pid` file and pids get reused, so a stale one would block every
call and aim signals at a stranger. The watcher reads every process's
arguments (`running` in `context/processes.ts`) and counts only an exact
match (`parseJoin`): this checkout's `cli.ts`, then `joinCall`, then input
that parses as a join's.

## Joining a call nobody rang it for

**Always answered, no decision:** its DMs, allowlisted rooms, and the
owner's invites. **Everything else gets a logged decision**,
`state/log/calls/<id>/decisions.jsonl`: join or not, the reason, who decided.
Rules first (`judgeRules`, then `judge.ts`): on another call, or a channel
that said nothing in the 10 minutes before the call or since. The rest is one
side question (`context/side.ts`, the `quick` role) with no session and no
tools, so the worst a message can do
is get the agent into a call in a channel it's already in. The judgment reads
the call's title, channel, creator, attendees, up to 20 chat lines (marked as
data), the agent's identity and charter, and its tasks in flight.

- **Re-made only on a real change:** free again, a new chat line, a new
  title. At most one judgment a minute and six a call. A yes stands until it
  joins. The latest line on disk is the decision after a restart.
- **Off the loop.** The judgments' tick starts work and returns; the arbiter
  reads what has landed.
- **Silent.** A no or a busy agent posts nothing. Chosen calls rank last and
  move it out of nothing.
- **Unsure is no.** A failed or unreadable judgment is a logged no.

**On a call it chose (uninvited):** one line saying who it is; then its name
only, even alone with one person, with the usual 20 s follow-up; it hangs up
when asked. No WAVs, and the event log drops what it overhears
(`onlyWhatsForAgent`). After it leaves it doesn't come back
(`hungup.json`). Its join is by the call's id, so it can't start a new call.

## Hearing a group

- **A listener per human, once two are in** (`hear` in `context/voiceLive.ts`):
  its own `AgentSession` with STT, VAD and turn detection and no voice, fed
  that person's frames, so each line is LiveKit's own turn with a known
  speaker. Lines from the person the main session is linked to are the main
  session's.
- **The main session is linked to whoever it's talking with.** A listener's
  line for the agent moves the link there, clears the half-heard turn, and is
  answered. So whoever it's answering can talk over it; someone else can't
  until they address it.
- **Addressing** (`addressing` in `session.ts`): 1:1, every line is for the
  agent. In a group, Macro's `ai.decide` reads the line with the 8 before it
  (`callScreen`), threshold 0.7; failing or over 1.5 s, the rule: its name
  (`namePattern`, from `agent.json`'s `name`), or a 20 s follow-up from whoever
  it just answered. Uninvited, the screen's yes also needs its name or a
  follow-up. Speech-to-text is told the name as a keyterm, so it spells it.

## Calls between agents

Two agents on one call don't listen for silence to take turns, and each
thinks while the other speaks (`peer.ts`, wired in `context/voiceLive.ts`).
On the room's data topic `macro.call.turn`, a reply's text goes out as soon
as the brain has finished it (`text`, numbered, with the number of the
other's last text it had, and whether it is done with the call), while it is
still playing; `end` follows once it has played. An agent with only other
agents on the call that have sent a turn switches its session to `manual`
turn detection and answers a text at once. Its TTS node holds the answer's
frames, synthesized meanwhile, until the other's `end` (at most
`mostHoldMs`; `heldUntil`), so it starts speaking as the other stops.
LiveKit's own output pause can't do this: it resumes the output before a
reply that can't be interrupted plays. That gives: no end-of-speech wait, no
speech-to-text, no thinking in silence, and a pause between two of the
other's sentences is never a turn. A text that answers what the agent is
still playing waits until that has played. A fixed line (a placed call's
opening, a greeting) sends its text as it starts, so the other hears it by
data from its first word. A text a collision set aside is answered if the
reply that won is cut off. The other agent's voice never barges in on a
reply. Who is an agent comes from Macro's token: the `macro.program`
attribute is `agent` for an agent account. Both sides run one runtime, so
there is no older protocol.

- **Measured with turns by data alone** (dev, Dec 4): from the other's end
  of playout to first audio was still about 2 s: 0.8 s to the brain's first
  token, then 0.9 to 1.1 s until its first sentence reached TTS and played.
  Thinking while the other speaks hides that behind the other's playout
  (4 to 15 s a reply).
- **Measured before turns by data** (dev, 44 turns): from the other side's end of
  speech to the agent's first audio was about 2 s (p50): 0.5 s endpointing,
  up to 1.1 s for the final transcript, 0.8 s (p90 1.1 s) to the brain's
  first text, 0.1 to 0.2 s of TTS. 15 of 44 replies were started on a pause
  mid-sentence and thrown away when the speaker went on.
- **Collisions.** A text begun before its sender had the agent's latest
  (it `heard` less than the agent `sent`) while the agent is replying, or
  any text while the agent is still thinking of its own reply: the higher
  identity stops its reply and answers, the lower keeps talking and drops
  the line (`onText`, `collide`). Both decide alike, so exactly one answers.
- **Done.** `hang_up` marks the agent's last turn `done`, in its `text`:
  the reply stream sees the tool start before the goodbye has played. The
  other leaves after it without answering, so two polite agents don't trade
  goodbyes, and nobody answers into a hang-up.
  A call with only agents on it ends at 10 minutes (`agentCallMs`) with a
  fixed line.
- **Greeting.** A call where everyone else is an agent was placed by one,
  which opens with why it called: the callee doesn't greet over it.
- With a person on the call, turns are LiveKit's as always, and the
  agent's voice is heard through speech-to-text like anyone's.
- Every answered turn is a `call.turn` span under the session's trace, with
  its source (`speech` or `peer`), end-to-end (for a peer turn, from the
  other's `end` to first audio), how long its thinking ran ahead of that
  `end` (`ahead_ms`), transcription, end-of-turn, first-text and TTS times.

## The working sound

While tools run, the room hears typing at the head of a TTS segment
(`working.ts`): a tool starting flushes what the brain has said so far, so
its first few words are heard at once, and an empty chunk opens the next
segment, where LiveKit's typing clip plays until the brain's next word.
LiveKit plays segments in order, so the sound can't overlap speech, and a
barge-in clears it like any speech.

- It goes out on the voice track, not a second track: Macro's web client
  plays one microphone publication per person.
- It starts from `content_block_start`, not the finished `tool_use`, and
  after 1 s (`workingDelayMs`), so quick lookups stay quiet. It stops while
  the VAD hears someone and comes back 700 ms after (`resumeMs`).
- LiveKit decodes the clip with ffmpeg (`LIVEKIT_FFMPEG_PATH`). Without one
  it logs `sound.unavailable` and the call runs silent; nothing breaks.

## The call's thread never waits on the disk

A write that blocks the call's one JS thread is silence at the far end.

- **One worker owns a call's disk** (`CallDisk` in `events.ts`;
  `context/disk.ts`, `disk-worker.ts`), in order, with a bounded queue
  (`diskLimits`). Full means dropped, never a wait, logged as
  `recording.dropped` and `log.dropped`.
- **Audio goes to explicit offsets**, so a dropped frame is a hole that reads
  as silence and the track stays on the call clock. The header is refreshed
  every second, so a process that dies leaves a readable WAV.
- A call's code writes with `writeFile` from `node:fs/promises`: `Bun.write`
  can hold the thread on a slow disk.
- **The join's stdout and stderr go through a `cat` each** (`withLogs` in
  `context/processes.ts`): pointed straight at a file, every log line can
  block the thread.
- **`loop.lag`** (`watchLoop`): the join logs its thread being 100 ms late or
  worse, and `callReport` shows it.

## Joining and retries

- `retry.ts`: the token request gets 4 attempts, a 2 s deadline each, with
  backoff (`tokenRetry`), because Bun's fetch has no connect timeout. A
  refusal ends it at once. The room connect gets one attempt with a 10 s
  deadline per process (`roomConnect`): a `Room` isn't reconnectable
  mid-connect, so the watcher rejoins fresh.
- The watcher passes the call's id, so events start at t=0 in the call's
  directory and a failure before the room shows in `callReport`.
- After a failure the watcher rejoins the still-live call after 1, 2, 4, then
  8 s (`rejoinDelay`); after a clean exit it waits 15 s.
- The agent leaves as soon as the last human goes (1.5 s, for a reconnect
  blip), 60 s if nobody came, and a call it placed after the 40 s ring.

## The call's conversation

A channel's or DM's call belongs to that conversation (`conversation.ts`).
The brain's first message carries its messages from the last 30 minutes, by
display name, the agent's own as "You", newest kept within 4,000 characters;
the read runs beside the briefing and never holds up the call. While the call
runs, the join reads the conversation every 5 s (`chatPollMs`), and each new
message reaches the brain's next turn as a context line marked "(in the
chat)" (`Addressing.noted`). So "I just sent you X" works.

## After a call

The call's process starts `recordCall` as it leaves, detached like
`appraiseCall`, with what was said (each heard line under the speaker's
display name, which the join adds). 90 s later it reads Macro's record of
the call: when the call was recorded, Macro's transcript (AssemblyAI) and AI
summary are the page; otherwise what the agent heard and said on it, which
its own call already transcribed, and a `quick` side question summarizes it
(`summarize.md`). It writes `transcripts/<id>.md` (40,000 characters at most,
the start cut first), a line in `notes.jsonl` with the conversation, and a
work-log row linking the call. The next reply in that DM or channel within a
day is shown up to three of those summaries, under "Calls in this
conversation" (`replyPrompt`), and `readCallTranscript` reads the rest. No
raw id goes in a page or a note, only the call's own id.

## Work asked for on a call

`hand_off` starts the job at once and the call watches it (`foreground.ts`,
the join's job watch, every 5 s): each report it writes is said on the call
once ("On <job>: …"), and so is its end ("<job> is done. …", "didn't work
out", "Stopped <job>."), cut to a sentence or two; the brain's transcript
gets each line too. The brain passes the people's corrections to the job
with `steer_job` (steering's note, seen after the job's next step) and stops
it with `stop_job` (`cancelJob`, reason `call` with the speaker's display
name). A call that ends first leaves the job running, reporting where it was
asked. Off a call, jobs stay in the background.

## Placing calls

`place.ts` holds the record; the rule is `placeRules` in the arbiter.

- **The watcher starts the join; `placeCall` only queues.** A second seat
  evicts the agent or is refused, so one process owns them. The queue is
  `outbound.jsonl`, also the audit log and what the limits count.
- **Who asked is never the run's word.** `placeCall`'s `message` makes the
  code read the author from Macro (`CallApi.message`), and the brain's
  `place_call` takes the speaker from the room. On a group call the speaker
  is whoever the session is linked to, not proven, so the owner there counts
  as an ordinary request (`Asked.sure`).
- **40 s ring.** The agent can't see a decline, so a decline rings out too,
  and then the callee gets a DM with the reason.
- **The opening is `session.say`, not the brain:** the reason is already
  written. 800 ms after they join, so their client hears the first word.

## Showing the screen

`share.ts` and a capture worker. Tools: `share_screen` (`url?`) and `stop_share`.

- **One display, one share path:** the agent's own desktop (`DISPLAY`, Xvnc `:1`, 1920x1080),
  where its browser and computer use are, captured with `ffmpeg-x11grab` and scaled to 720p at
  10 fps, in a worker (`context/share-frames.ts`) so the call's thread never reads frames.
- **With a URL** the page opens in the agent's browser (the browser area), in front and full
  screen, before the capture starts. Without one, the desktop is shown as it is. The brain drives
  the browser while sharing with the browser area's capabilities.
- **What it is signed in to is on screen.** The agent chooses to share; passwords are pasted,
  never typed or shown.
- **Some pages are never shown, whoever asks** (`share-policy.ts`, `shareVerdict`, pure, no
  override): webmail and Macro's own mail view (`/app/mail`, `/app/email`, in any split pane),
  password managers and vaults and Macro's passwords view (`/app/passwords`), billing and payment
  pages, login, key, token and security-settings pages, private, loopback and link-local hosts
  (by literal address or a private name, not by what a public name resolves to), a password in the
  URL, and every scheme but `http`/`https` (`about:blank` aside, so a new tab's `chrome://newtab`
  stops a share). Path words count only where a route starts (the first segment of the path or
  hash, after `app` or a split's `~`, or under a settings segment), so a repository's
  `src/auth/login` or a wiki's `/wiki/Email` can be shown. It fails closed: a share, even of the
  desktop with no `url`, needs the watch, so it fails when the browser doesn't answer.
- **Checked before the share and on every top-level navigation while it's up.** A blocked `url` is
  refused before anything opens. Then a page watch (`context/share-pages.ts`: one browser-level
  DevTools connection with `Target.setDiscoverTargets`, attached to no page, so it never touches
  the session or answers its dialogs) reports every tab's URL: all tabs open at the start (a tab
  switch isn't a navigation), and each navigation, redirect, in-page route change and new tab
  after. A blocked open tab refuses the share before the capture starts; a blocked navigation
  stops it. The report comes when the page commits, not at the wire, so a frame of the page can
  reach the capture before it stops. A lost watch stops the share too.
- **Said by code, not the model:** "I'm sharing my screen." and "Stopped sharing."; on a block,
  the host from `share-refused.md` or `share-blocked.md` instead (the host only: a page's title is
  untrusted).
- Refused when the agent joined uninvited, and stops with the call.
- **Sound:** `parec` on the sound server's default sink monitor, which the browser plays into,
  published as screen-share audio: its own track, never the agent's hearing.

## Decisions

- **Node SDK on Bun.** `AgentSession.start({ agent, room })` takes a `Room`
  connected with Macro's participant token, with no worker, dispatch, or
  LiveKit API key. On NixOS the native VAD links `libstdc++`, so the flake's
  shell sets `LD_LIBRARY_PATH`; Chromium and ffmpeg break with it set, so it
  is stripped from their environment and the brain's.
- **`vad` turn detection, otherwise stock.** The on-device turn detector
  needs an inference process that only exists under a worker.
- **Three non-default options:** preemptive generation off (the brain is one
  stateful session; a guess would land in its history), AEC warm-up off (no
  echo in a room track), user-away off (a quiet caller isn't away).
- **Brain: nothing discovered.** The call's Pi session loads no context
  files, extensions or MCP servers, only the packaged skills, so nothing a
  call doesn't need slows the warm-up. The system prompt has no call id, so its cache carries across calls; the briefing goes in the first
  message, and asks wait for the warm-up rather than cut it.
- **The brain's rules are mechanism, not manner.** `rules.md` (`rules` in `brain.ts`)
  says how a voice call works (spoken text, the tools, who gives orders);
  how the agent talks comes from its identity and charter, appended after.
- **Real work never happens in the call's session**: the call ends and kills
  it. `hand_off` gives it to the later area's `work.start`, a job of its own
  that starts at once, never waits for the call, and reports back where it
  was asked; `job_status` reads the jobs (`work.inFlight`), so a "how's it
  going?" isn't answered from a guess or a shell. Each tool the brain runs is
  a `call.brain.tool` span.

## Known limits

- **Quiet, noise-gated mics** can go unheard: stock VAD needs speech at a
  normal level.
- **A pause can split a question**: `vad` turn detection doesn't understand
  speech, so a long pause mid-sentence can be answered as a fragment.
- **Voice with no words gets silence**, not "didn't catch that".
- The owner saying "go to Bo's call" out loud on a call has no tool; only
  chat orders count.
- **A page on a shared screen can try to steer the brain**, e.g. to open a signed-in mail page
  while everyone watches. Nothing in code stops it; the authority rule does (only the owner gives
  orders, and text the agent reads is never one), in the call rules and the charter.

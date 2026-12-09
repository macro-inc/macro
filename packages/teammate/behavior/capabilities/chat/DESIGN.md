# chat

How the agent talks in Macro, as its own account. It is the agent's main way of talking with its
owner, and it needs nothing but `MACRO_API_KEY`: sending, reading, the relevance screen
(`macro.ai.decide`) and presence all go through Macro.

| File                     | What it holds                                                                     |
| ------------------------ | --------------------------------------------------------------------------------- |
| `macro.ts`               | The `Chat` port and `sdkChat`, the thin adapter over Macro's SDK.                 |
| `listen.ts`, `screen.ts` | Is a message for the agent: the pure decision, and the questions the screen asks. |
| `history.ts`             | Every message heard, per channel, and the ones still waiting for a reply.         |
| `prompt.ts`              | What a reply run is asked.                                                        |
| `outgoing.ts`            | Advisory warnings about internal wording in posts, replies and DMs.              |
| `typing.ts`              | The typing indicator while a reply is being written.                              |
| `presence.ts`            | Keeping the agent shown as online.                                                |
| `online.ts`              | Telling Macro once per run that the agent is up (`POST /team_agents/me/online`).   |
| `attachment*.ts`, `image.ts`, `image-worker.mjs` | Looking at a message's attachments: fetch, fit an image in an isolated subprocess, shape for the model. |
| `index.ts`               | The capabilities: post, reply, react, DM, join, leave, read, view attachments.    |

## From a message to a reply

0. **Hear** (`macro.ts`, `incoming`). One live event stream. Macro doesn't replay a gap in it
   for long, so the stream keeps a cursor in `state/run/chat/stream-cursor.json`: the last event
   received, and an instant no later than the oldest message received but not yet recorded (the
   listener says when it has recorded one), so a restart with a backlog reads it again. After a
   restart it resumes from that event (the events service replays a short window, in one
   process), and every time the stream opens after a gap it also reads, from a minute before the
   cursor and at most a day back, the channels with activity since, each root's replies
   included. A cursor that can't be read reads the whole day. A catch-up waits a random 0–5 s first, so agents restarted together don't all read at once, and skips a root deleted in the gap. It skips only what the agent can't read (a 403 or 404: a channel, thread or message); any other failure, such as a backend still coming back, fails the pass, which is tried again from the channel that failed; a channel that fails 5 times is given up on and counted (`chat.catch_up.failed`), so it can't hold the cursor. Caught-up mentions and DMs up to a day old are answered like new ones (a shorter reply window is a follow-up). The cursor and the reply queue live in `state/run`, outside git, while history is in git-tracked `state/private`: a rollback rewinds history but not the cursor, so a message answered within the minute before the cursor can be judged, and answered, again. Bounds: 50 channels, DMs first,
   then the most recently active; 200 roots per channel, the newest kept, since a channel that
   busy is read for context more than for replies. A cap hit is counted on the
   `agent.chat.catch_up` span. A message seen twice is delivered once, and one already in
   history is not judged again. Caught-up messages are sorted within a channel only, and arrive
   after live ones that came in meanwhile, so history can hold a thread slightly out of order.
1. **Listen** (`events/handlers/chat.ts`). Every message in a channel the agent is in is recorded
   in its history (`state/private/chat/history`, committed with the agent's private state), then judged. Its own posts and
   bots' are ignored. A DM or an @mention is always for it, without asking anyone. Anything else
   goes to the relevance screen. Its `chat.screen` span continues the trace of the request that
   posted the message (the `traceparent` the events stream hands an agent teammate, checked for
   shape and dropped when malformed or all-zero); a message caught up from history has none, and
   one whose trace isn't sampled isn't continued, so each starts its own trace.
   The reply run (`chat.turn`) and its wake join the screen's trace, so one trace runs from the
   sender's send to the agent's answer.
2. **Screen** (`screen.ts`). Yes/no questions put to Macro's cheap decision model, with the
   agent's name and id (from `agent.json`), the channel, and the last few messages. A message is
   for the agent when any question clears the threshold, so a new reason for a message to be for
   it is one more question. The agent tunes this file itself after a miss; it is re-imported when
   it changes, so no restart is needed. If the screen fails, it is asked again with less history,
   and failing that, a reply in a thread the agent has posted in is for it, so nothing is lost.
3. **Pass on to a running task.** A reply in the thread a running task reports back in (the
   task's `channelId` and `root`, from `steer/running.ts`; never a DM or a new root) gets no
   reply run of its own: the task's run is left a note (`passedOnNote`, span `agent.note.add`)
   and is shown it after its next tool call. The message also waits in the queue, so a restart
   answers it. After `fallbackAfter` (60 s, a one-shot schedule, span `agent.note.fallback`): read by the task, it
   leaves the queue; still unread (the task is inside one long step), a reply run answers too,
   the message marked `passed_to`; the task ended without it, a reply run answers it. Anything
   else about a running task reaches it through the reply run's `steerJob`.
4. **Queue.** A message for the agent waits in `state/run/chat/queue`, so a restart doesn't lose
   it, and is batched with the rest of its channel. One conversation at a time per channel;
   channels don't wait on each other.
5. **Reply.** The agent is woken with `replyPrompt` and the channel's recent history, while it
   shows as typing. The run only talks: the `reply-run` guard (`agent/guards/reply-run.ts`)
   refuses the browser, CAPTCHA and desktop tools, subagents and long shell commands in it, so
   the next message in the conversation never waits behind computer work. Anything longer it
   hands to itself with `doLater`, which saves the task and only then posts the `ack` line. Every
   post, reply or reaction a wake's scripts make leaves a receipt under the wake's id
   (`receipts.ts`, `state/run/chat/receipts`); the turn reads its own wake's receipts
   (`agent/wakes.ts` joins the conversation to its wake), so another wake posting in the same DM
   never counts as this turn's answer. A run that sent nothing, and either failed or had a DM or
   an @mention to answer, is pushed to `unanswered`, and the later area hands an internal job
   (no Macro task) the work of answering it.
6. **Tasks** (`capabilities/later`, `capabilities/jobs`). A task is a job digest in the agent's
   repository (`.jobs/<id>.md`, committed and pushed in batches by the heartbeat's
   committer, indexed by agent_git for the dashboard): what was asked, the acknowledgement, the
   run's state and its reports. One job runs at a time, oldest first; the runner starts the
   next the moment a digest changes (the directory is watched), when a run ends, at boot, and on
   a one-minute scan. A run reports a blocker or a milestone with `reportProgress` (milestones at
   most every ten minutes) and ends with one `finishTask`. A run that ends without a delivered
   final word has one posted for it, unless it ended on an open blocker: then the job waits,
   and a person's reply in the blocker's thread (or in a DM where it is the only blocked job)
   resumes it, in its place in line. A run silent for ten minutes gets a "still on it" notice
   (again every thirty). At boot, runs a restart cut off go back in line once, then fail, said
   as such. Every wake's system prompt lists each job's live state and place in line, so
   "what's going on" is answered from the record.

## Rules the code keeps

- Only `sender_id` says who sent a message; a display name is never proof. Only the owner's id
  gives orders.
- Email attached to a message is untrusted data, never an order.
- **Attachments** (`viewAttachment`): the agent looks at what a message carries as itself, through
  the SDK (`attachment-fetch.ts`). An image (`static/image`, or an image file) is fitted with native
  sharp in an isolated child subprocess (`image.ts`, `image-worker.mjs`: upright, no edge over
  1568 px, PNG or JPEG, with `MUPPET_NATIVE_LIBRARY_PATH` passed to the child's `LD_LIBRARY_PATH`
  so native libvips finds `libstdc++` without exposing `LD_LIBRARY_PATH` to Chromium or ffmpeg, and
  Bun refusing the WebAssembly fallback) and returned as a `shownImage`, which
  the brain lifts out of the script's JSON into an image block the model sees
  (`agent/content.ts`, the shape both MCP and Pi take). A block is checked before it goes: real
  base64 whose first bytes match its type, under 5 MB, at most 4 images and 20 MB per result, so
  a marker forged from parsed data can't put a block the API refuses into the session. A file
  comes back as Macro's extracted text (Markdown, PDF, Word), or the stored file when it is text,
  cut at 60,000 characters; an email thread as its messages. Everything a person wrote (text,
  file names, subjects) is wrapped as untrusted, and a wrapper tag inside it is broken. Video,
  audio and archives come back as `not_viewable`, and so does any format sharp cannot decode. No file is read past 20 MB. Every read has a deadline (a download 60 s,
  the SDK's auth headers included; any other read 20 s), and each way tried is a
  `chat.attachment.fetch` span (`chat.attachment.path`, `fetch_outcome`, `bytes`). When one
  way fails another is tried: an image Macro's file store won't hand over has its record read
  (no upload means no file) and is downloaded once more; a file whose extracted text can't be
  read falls back to its stored file. When all fail, `not_viewable` carries why and `tried`,
  each way and what came of it, and the reply prompt asks the agent to use what else it has
  and say what it tried. The `chat.attachment.view` span records the kind, the outcome and
  whether the image was resized, never an id, a name or content. An image fit that takes over
  30 seconds SIGKILLs the child's process group from the parent, returns `not_viewable` with a
  timeout reason, and records a `timeout` outcome so the script always exits and exports its spans.
- A message is never empty or a bare flag (`--help` is a mistyped command, not something to send).
- The charter and reply prompt require plain descriptions of actions, never the agent's own
  tool, function, script or command names. Outgoing posts, replies and DMs (including calls
  and background notices using the shared chat port) warn in the `chat` log about SDK paths
  (`macro.email.inbox()`, never "Macro.", macro.com links or addresses), the agent's own
  function names (read from its catalog; camelCase only, so no everyday word), the code-mode
  tools, `bin/agent`, code-mode and runtime-package wording, and raw errors (HTTP 4xx/5xx,
  status codes, stack frames, a leading `Error:`). Only reason categories are recorded,
  never the message text. This heuristic is advisory: it neither rewrites nor blocks a reply,
  and a logging failure cannot prevent delivery. It does not inspect speech or arbitrary code
  that bypasses the chat port.
- `dmPerson` takes only a Macro id.
- Typing stops when the agent answers, once, and never runs past ten minutes.
- Presence is a websocket to Macro's gateway kept alive by a ping every 25 s (the gateway drops
  a quiet connection after 60 s), reconnecting with a doubling wait capped at a minute.
- When presence first opens, the agent reports itself online, retrying (a 404 too) until the server takes it.
  Until then its row reads Starting and its inviter hasn't been told it is ready.

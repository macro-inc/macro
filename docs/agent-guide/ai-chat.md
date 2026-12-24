# AI Chat (Agents)

## Delete an agent conversation

Deleting a conversation from its title menu returns its split to the preceding
page. With no preceding page, the split closes when another split is open; a
lone split returns to Agents. Background tabs showing the deleted conversation
also return to their preceding page, or to Agents when nothing came before it,
without closing or switching tabs. The deleted conversation is removed from Back
and Forward history. The same behavior applies to standalone phone sessions.

## Add existing items by dragging

Drag an email thread, document, task, channel, Drive item, or project onto the
Home, Agents, or AI chat composer to add it as mention context, just like the
library/mention picker. Context is appended to the draft, regardless of the old
caret position. The source item stays in place and the draft is retained.
Dragging a selected row adds its selected items. Only the composer under the
pointer receives them; loading, read-only, disabled and dictation surfaces reject drops.
Native files still use the upload/attachment path.

Release outside a target or cancel with Escape to add nothing. Pointer cancel
and window blur also cancel; the preview and drop indication clear on every
termination path.

## Agent Activity in an agent session

The first side panel section, **Agent
Activity (N)**, lists items the agent changed in code mode. It appears only
after the session has activity rows; older sessions without rows keep it
hidden. Each row shows the item's icon, name, latest step (`Edited (xN)` for
consecutive repeats) and time, with a dot until you have seen it. Clicking a
row opens the item (Shift-click for a new split).

The list has a fixed 300px height, scrolls inside the side panel, and fades
its edges where it has more. Moved rows slide to their new place and an updated
row flashes as it lands. While the pointer or keyboard focus is inside the
list, or it is scrolled away from the top, incoming activity waits behind an
**N new** pill; a tap's leftover focus on touch does not hold it. Press the
pill to catch up, or leave the list at the top. An entity without a resolvable
name shows its type and cannot be opened. There is
no show-in-conversation action because activity correlation does not identify a
transcript position.

Verify with a code-mode session that changes the same entity several times,
then changes another. Keep the pointer in the list during the next change and
confirm its rows and scroll position remain still until **N new** is pressed.
Repeat with keyboard focus and a scroll position below the top. Check the
300px section height, the slide and flash on update, row hit targets on touch,
and the hidden section in an older session.

Agent session split headers show other current viewers' avatars, excluding your
own, with up to three avatars and a count for additional viewers. Presence uses
the resolved session ID, including sessions opened from the create menu. Open
the same shared session in two signed-in browser contexts and check that each
shows the other viewer; closing one session removes its avatar from the other.
Desktop and touch headers use the same avatar group.

User-sent messages in chat and agent transcripts use an ink-colored bubble with
`InvertUtil` in light themes. Dark themes use `Layer depth={3}` for the slightly
lighter bubble with the normal text palette. Preview Markdown and controls at
`/app/debug/ui?ui=invert-util` under **User-sent AI message**.

Prompt bubbles show only user text: the private `<m-agent-context>` prefix
stays in the agent payload but is stripped before Markdown rendering, for both
the optimistic echo and stored prompts after reload. Queued previews and editors
also hide it; editing a queued prompt preserves its private prefix on save.
Verify with a context-bearing prompt before confirmation and after reload.

A prompt shows a quiet line under its bubble (`data-testid="prompt-footer"`):
when it was posted, and, for a prompt delivered from elsewhere (a mention, a
follow-up in a discussion, an assigned task, a handoff, a routine run), where
it came from, such as `via @mention in #eng · 2:02 PM`. A prompt typed in the
session shows only its time. Click the origin to open that place: the message
in its channel or comment thread, the task, the email, the call, the routine,
or the session that handed the work off. The context the agent was given stays
hidden. A prompt still sending shows no line until the log confirms it.

A finished agent reply shows when it was sent under its last line
(`data-testid="reply-footer"`), in the same treatment as a prompt's time: the
moment its turn ended. A reply still running, history a runtime replayed on
load, and a turn stopped before the agent said anything show no time.

## Connecting an app from an agent session

When existing tools cannot handle a request, agent sessions can use
`DiscoverConnectors` to search Pipedream by app name and inspect an app's actual
tool list. Expand the discovery row to see the results. An app name alone does
not establish that the requested action is supported.

For a suitable unconnected app, the assistant offers **Connect <app>**. Clicking
it asks the server how to connect (`POST /connectors/app/{slug}/connect`) and
follows the answer: the embedded connect dialog over the agent transcript on
web, or a consent page in a new tab, and the session continues once the server
records the connection. In
native apps, consent opens in the system browser, which returns to Macro on its
own after authorization (**Return to Macro** is the fallback link). The waiting
dialog's **Done** asks the server to record an account the flow created, and callbacks
from canceled or expired attempts cannot resume the agent. After the
backend verifies and registers the connection, the agent session sends a visible
continuation message in the same conversation. Before that message reaches the
agent, the harness hands the live session its permitted connector servers again
(a `session/resume`), so the next turn can use the new app. The native Macro
runtime and sandboxed coding sessions support this; a runtime that cannot resume
a session picks the app up when it next attaches. The unsent draft
is preserved. Closing authorization or a failed registration sends no message.
If the conversation changed or was closed during auth, there is no automatic
continuation; the connected app remains available for the next request.

Verify with an unconnected app: inspect its tools, click Connect, cancel once,
then complete authorization and check that exactly one continuation appears and
the assistant can discover the app's tools. Also verify a disabled connection
does not display as connected. Regular AI chat does not expose discovery or
automatic continuation. A selected-app agent keeps its configured MCP scope;
authorization does not add apps outside that scope.

## Checking first-response latency

From outside an editor, press `c`, then `a` with search mode off (or choose Agent),
type a prompt, and press Enter.
Repeat with the default model and with an explicit model/effort selection.
The first visible output and the first answer text should appear as they arrive;
later chunks can arrive in batches. Reasoning or a tool row should not delay the
first prose. Verify a second prompt and a reload preserve the complete answer.
A model selected before the first prompt is part of the create request, and the
runtime starts on it; no model change appears in the new session's transcript.
Resuming or reconnecting a session also applies its saved model without a
line — that is not a switch the user made. A selected effort is confirmed
before the first prompt; settings the runtime already reports do not need
another control request.
A model the user picks mid-session is a line between turns. Work from before
the change stays above it; anything the agent says after appears below it.
With `enable-first-prompt-on-create` on, the default agent's first prompt rides
on the create (`prompt` + `promptActionId`) and no `/control` request follows;
a persona, effort, or speed keeps the control request. Either way the prompt
shows as one bubble that the logged row confirms in place.

Switching a disconnected session's model wakes its runtime first; the
selector re-enables with the new model's options once the runtime answers.
The wake replays the session, and a viewer whose live log subscription falls
behind that burst is closed by the server; the client reopens it at once and
refetches the log, so the answer still arrives live. If it is missed anyway,
the client reads the log after 10 seconds, and after a minute it takes back an
unconfirmed change, so the selector shows the runtime's model again and stays
usable. `agent.session.confirm_control` records whether the live feed or the
reread settled it, and `agent.session.log.follow_resumed` each reopened
subscription.

Macro's in-process agent opens each reply with a line from a fast model
(`gpt-5.4-mini`), usually within half a second of Enter. Small talk
("hi there", "thanks") gets that line as the whole reply, and the chosen model,
already started alongside it, is cancelled. A real task ("what is on my calendar tomorrow?") gets a short
opener ("Let me check your calendar."), then the chosen model's answer after a
blank line, with no second acknowledgement. The opener answers the user's
words, never the prompt's hidden context. The sent prompt is fully opaque from
the first paint, and its `Context` chip is already in place, so nothing shifts
when the server confirms it.

A session started by mentioning the agent in a thread (for example `@macro` in a
channel) gets no opener. Its thread reply is one message that updates only as
each passage finishes, so the line would arrive with the text after it. The
reply starts with the chosen model's answer.

Repeat from a fresh tab using Home, Agents, and a document's Chat action.
Focusing an agent composer prepares its transcript renderer locally; focus alone
must not send a prompt. Record navigation and focus time separately from typing
and Enter-to-first-answer time. Check the first readable agent words in the DOM,
not a loading indicator or a bare Markdown delimiter.

Verify transcript startup against a production build as well as the dev server.
The first fold should load a compiled `fold.worker-*.js` script and its WASM
assets; importing the client alone should not construct a worker. A
`data:video/mp2t` worker URL indicates raw TypeScript was packaged as an asset.
An empty worker startup error does not by itself establish that the tab is stale.

While a reply streams, the transcript follows its end. Pressing a disclosure in
it (a tool group, a tool row, a thought) stops following, so what you open stays
under the pointer while text keeps arriving below; scrolling back to the bottom
or the jump-to-latest button follows again.

Repeat from Home, Agents, and the create menu with an already-ready session.
The first prompt can be accepted before its destination mounts; navigating into
the session must keep the same streamed turn without restarting its load. Also
leave a pending destination, then reopen the session and confirm the sent prompt
and complete answer remain available.

The `agent.prompt` trace separates raw fold text (`first_text`) from mounted
answer DOM (`text_mounted`), readable visible text (`first_text_rendered`), and
its paint (`first_text_paint`). Only the final milestone is a visible-response
success. Bare Markdown prefixes and code-toolbar labels do not count. With only
a code toolbar visible at a scroll boundary, verify the milestone waits until
the code itself scrolls into view. A hidden tab reports `hidden`; raw text without
a visible renderer within ten seconds reports `not_rendered`, including whether
a renderer mounted and stayed attached.
`submit_surface` uses bounded composer categories, including explicit Home,
Agents, and mobile origins so a neighboring split cannot mislabel the submit.
The fallback recognizes Drive documents; an ambiguous split reports `other`.
All milestones omit message contents. Compare these timings with created,
loaded, configured, delivery, and fold timing to distinguish startup, transport,
and rendering delays.
The same stages are available immediately in DevTools as
`performance.getEntriesByType('measure')` entries named `agent.prompt.*`, with
session ID in `detail`; the `agent.prompt` entry includes the final outcome.

## Working with projects

Project tools can list, read, create, update, delete, and share projects, and
read project activity. Backend tool names use `Initiative`. These operate on the
native Projects views in Tasks. Agents set or clear a task's project with
`SetEntityProperty` on the task's `Project` property.

In-memory agent tool rows appear as pending as soon as the model names the
call. Partial argument previews update at most every 250 ms and stop after
16 KiB; execution replaces the preview with the full input. Cancelling while
the model writes arguments closes the row as failed without executing it.
Verify with a long document creation request, cancel once mid-write, then
reconnect after a completed call and confirm its final input and result replay.

Each completed tool row has an expandable result toggle, including empty results
and per-task failures. Project chips open the native project. Shift-click opens
another split. **Result data** reveals the complete returned response. Successful
mutations refresh the project views.
Deleting a project shows its result without a link to the deleted project.
Failed project deletions show `Not deleted`.

## Acting on items

The assistant can take the same item actions as the app's menus. Messages
and comments: edit, delete, or react to channel messages; edit or delete
document comments; open a DM. Items: move to trash, duplicate, rename, change
sharing, favorite, and mute or snooze notifications. Also: create CRM companies
and contacts, merge duplicate companies and people (admins and owners),
rename or delete calls, create skills, and run or delete routines.
Edits and deletes act as the message or comment's author, so the assistant
changes its own messages as itself and the user's as the user. Reactions are
always the user's. Each row names the item with a chip that opens it; edit and
sharing rows expand to show the new text or settings. Verify with throwaway
items, since these mutate real data.

### Selective CRM email contribution

The member's rule API is behind a default-off rollout flag; public code-mode SDK
wrappers follow in the next phase. A member-authorized agent may activate rules
directly once available. Inspecting settings is read-only and does not enroll the
member or move backfill work. Use the exact returned policy observation for an
explicit sharing mutation; a conflict requires inspecting and deciding again,
never an automatic token refresh and retry. Scoped credentials cannot grant
contribution.

Explain that one matching participant shares the whole eligible thread, including
past and future messages; contact/company selectors follow live records, and
private-thread/domain exclusions always win. Preview results contain counts only,
may be partial, and describe the member's own mailbox copies. A teammate may still
contribute another copy. Narrowing or withdrawing preserves CRM records and
interaction dates. Report active only after the server commits; a recorded retry
is evidence of that earlier operation, not current state. Members can inspect
private history and saved definitions even with CRM viewing off. A request to
inspect mail is not permission to contribute it.

### Requesting access the user lacks

A write the user can only view fails in code mode with `MacroForbiddenError`
(a 403). The agent should say the user can only view the item and offer to
ask its owner for edit access; only after the user agrees does it call
`<item>.access.request('edit')`. The owner gets the same request the Share
menu sends, from the user, and **Share → Permission requests** shows it. The
agent reports the request as pending and who reviews it, and retries the write
only after `<item>.access.state()` shows edit access. To verify, have a
view-only user ask an agent to add a task to a project they can only view,
agree to the request, grant it as the owner, then ask the agent to retry.

## Agents opening items for you

An agent's program can open an item in the tab you typed the prompt
in (`macro.ui.open`). It arrives in a new pane beside the agent's
conversation (a new pane at the end when no pane shows it) and slides in from
that side while the other panes glide aside; with reduced motion it only fades
in. Your pane stays active and a composer you were typing in keeps its caret.
A toast reads **Opened by <agent>** with **Undo**, which slides the pane back
out and restores the layout; if the pane has unsaved changes and you keep
them, it stays on screen and **Undo** is offered again. An item already on
screen, including a list view such as Tasks, is left as it is. When there is
no room for another split (a narrow window), nothing is replaced: the toast
says the agent wants to open something and offers **Open**. An item an agent
opened is not marked read until you click or type in its pane, and Undo
doesn't mark it read either.

Only the tab you typed in opens the item, not a tab duplicated or opened from
it. Only prompts typed in the agent composer carry the tab, including the first
prompt that starts a conversation: channel and DM
mentions, routines and triggers answer `no_client`, and the agent links the
item in its reply instead. Agents never open anything on mobile, flag or not:
in the iOS and Android apps (iPad included) and in a touch browser on a phone,
held either way, a prompt carries no tab, so the agent links the item, and the
tab ignores any `ui_command` frame. A phone is a touch screen whose short side
is under 640px, so a phone turned sideways stays off. Routes are closed to
agents unless they opt in (`OPEN_TO_AGENTS` in `apps/web/src/routes/routes.ts`),
so settings, calls, composing mail and debug views are refused on the server
and again in the tab.

To verify, ask an agent "create a short document called Launch plan, then open
it next to this chat", watch the pane arrive, press **Undo**, and repeat with a
channel message link and a settings page (refused; linked instead).

## Phones with new agents enabled

**Agents** opens the new conversation list on phones,
including GitHub PR state and links. Tap a row to open a full-screen conversation;
the header back button returns to the previous screen, or Agents for a direct link.
The session hides the bottom navigation dock and its islands through the shared
floating-region owner; its composer sits in the bottom accessory with safe-area
and keyboard clearance. Header Back and swipe-back still return through split
history, restoring the dock on the Agents list and other Agents pages.
Narrow touch layouts have no docked conversation side panel. Above 720px,
including unfolded Duo, selecting a session or legacy chat opens it in the
right preview instead of a standalone split. The Agents sidebar stays left and can
be hidden from its title row or reopened from the leading header control. **Changes** opens a full-width,
unified diff with **Back to conversation**; returning preserves the unsent draft.

The phone collection uses one measured floating header and one vertical list scroller. The scroller reserves the island row with top padding. Waiting on you, Favorites, and Conversations each contain their own normal in-flow heading and rows. Headings scroll with their sections instead of sticking over list content. Archived uses the same structure, with its heading immediately below the islands. Section gaps and padding own the spacing; the embedded empty panel does not add another scroller or top inset. All phone list headings and row-leading slots share the 24px line, including Waiting, Favorites, Conversations, and Archived. The rows share a fixed-width leading slot, so their icons and title text align.
The phone list shows startable custom agents as bubbles, followed by the Waiting on you and Favorites cards, then the **Conversations** section and its remaining rows. The hamburger opens the shell's left navigation drawer with Conversations, Archived, an Agents row with New agent, and routines with their schedules and New routine. Custom agents appear only in the bubbles, not as drawer rows. Choosing a destination closes the drawer. The Agents roster and Routines list keep the hamburger when opened from this drawer; external links and other entry points retain Back. This choice follows the current history entry on Back and Forward. Archived keeps the hamburger, has no bubbles or Back button, and retains the dock and accessory composer. Conversation and archive totals appear only after all pages load. Empty views use the shared AI illustration without search or filter controls; **Start a conversation** focuses the existing composer. Tap a bubble to focus that composer with its agent selected. Long-press a row for entity actions; the quiet shared touch highlight spans the full row rather than a bright title-only button. Use the Agents composer or global create menu to start
a conversation. Returning to the list and reopening the composer preserves the
draft, attachments, agent, model, repository, and branch. Tap the model pill to open its card. Thinking and Speed change there without dismissal; tap the name to open the agent/model sheet. The sheet lists recent agent bubbles, Auto, Recent, Suggested, and More models. Suggested has one row per model line (Opus, Sonnet, GPT Astra, ...) under its newest release's name, excludes Auto and Recent, and follows that line to newer releases; picking a release in More models pins it. More models pushes a complete provider catalog in the same sheet. An agent card has a Model row that opens its runtime's models without changing the agent. Picking closes the sheet; Back returns to the card. Search filters all available models and agent names. Unavailable agents retain their existing connection action.

The floating mobile composer appears only on **Agents**; Home and other views
keep their New action or their own reply/comment composer.

The phone Agents composer is a chrome island above the dock. At rest it is a
46px pill with the vertically centered “Message Macro AI” placeholder or a
one-line draft, and no Send control. Tapping the editor expands it to show
attachments above the text, then Add on the left and model/agent, dictation, and Send on the right. The microphone sits immediately before Send.
The 46px pill expands continuously with its corner radius and editor insets;
the shape grows over 200ms and controls fade and scale in during its final part. Empty blur reverses the
transition without moving the list behind it. Reduced motion skips the transition.
The editor, controls, and attachment owners stay mounted while clipped or inert. Home keeps a separate draft and attachment store.

The expanded composer shows icon-only Chat and Code tabs above the island.
Code shows a content-width repository-and-branch pill beside the tabs. The
repository and branch each open their own sheet; selecting a new repository
resets the starting branch. A paired local runtime locks its branch to main.
The composer stays expanded while repository, branch, or model overlays are open.
The model pill shows the selected name, a non-default Thinking level, and a nonstandard speed glyph. The default Thinking level stays hidden in the pill. Thinking and Speed live on the card; its name opens the model sheet. Dismissing restores editor focus.
Tapping an agent bubble selects its agent and focuses the composer during the
tap, as required for the iOS keyboard; changing Chat or Code afterward remains possible.
Outside taps collapse the island. The touch keyboard's Enter inserts a newline;
Send submits text and attachments. Active session composers retain their existing
controls and send/stop behavior.

Home/list composers, search, the create menu, folder AI creation, contextual
**Chat with AI**, and onboarding prompts all start new agent sessions, with or
without the flag. Existing legacy chat rows still open their original chats,
read-only (see [Legacy chats are read-only](#legacy-chats-are-read-only)).

While an agent works, a draft can be sent to its queue; queued messages send in
order as each turn ends. The busy composer offers **Send** with a draft and
**Stop** without one. Each queued row offers **Steer** while a turn is running,
to interrupt it and send that row next. Steer stays available while a previous
one is starting; read-only sessions don't get it. On desktop, a plain Enter with
no text and no attachments presses the top row's Steer (the newest queued
message), once per press; with no Steer to press it does nothing. A draft with
only attachments still sends them.

Phone verification: check portrait and landscape with touch emulation. In the
Agents composer, enter multiple lines and tap Send, attach, or the model control;
blurring the editor during the tap must not collapse or move the controls. Then exercise
list → new conversation → back → new conversation, a row and direct session link,
the model sheet and repository controls, queued sends, and Changes → back. Check
that composers remain above the keyboard and neither Changes nor headers cause
horizontal overflow.

## Uploading files with AI

`UploadFile` accepts a filename and standard padded base64 contents, up to 25 MiB
decoded. An optional project ID places the file in a folder the caller can edit.
Use `CreateDocument` (in code mode, `macro.documents.create`,
`createSpreadsheet` and `upload`) for generated text and native Macro
spreadsheets. Agents with
code execution should construct the base64 argument from the original bytes;
the tool cannot access an agent's local path or download a URL.

Code mode hides `UploadFile`. Its programs call `macro.documents.upload({ name,
content, project })`, which sends the raw bytes to the storage host's
`POST /documents/upload` under the same limit and folder rule, read a stored
file (including an email attachment's `toDocument()`) with `Document.bytes()`,
and attach documents to messages with `channel.send(text, { documents })`. The
sandbox reaches only Macro hosts, so presigned upload URLs fail there.

The tool row displays the filename and, on success, **Uploaded**. Expand it to
open the created document and see the uploaded byte count. Success means the
bytes reached storage; previews, DOCX conversion, Markdown initialization, and
indexing may finish asynchronously. Invalid contents, oversized files, and folder
permission failures should display a failed tool call without a successful result.

## Generating images with AI

`GenerateImage` takes a text prompt, renders it with Google's Nano Banana image
model, and saves the result to static file service. An optional aspect ratio
(`square`, `landscape`, `portrait`, `widescreen`, `tall`) controls its shape.
The response includes `staticFileId`, the permanent image `url`, intrinsic pixel
`width` and `height`, and ready-to-send `markdown`; it does not
create a document or take a filename or destination project.

For edits or variations, attach photos with the existing paperclip or use Macro
image documents the user can view. Pass up to three references in `referenceImages`,
for example `[{"type":"staticFile","id":"<UUID>"},{"type":"document","id":"<UUID>"}]`.
For an uploaded photo, use the UUID from `/file/<id>` in its attachment URL;
for a document, use its document ID. Describe the edit in `prompt`, referring to
image 1, image 2, and image 3 in array order. A description alone does not send
the photo to the image model. For a previous generation, use its `staticFileId`
with type `staticFile`. Each result is saved as a new static file.

The result appears directly as an image outside grouped tool calls, loaded from
its SFS URL without a filename header or document navigation. It preserves its
aspect ratio and fits the available width. A status appears while generation is
pending; a failed image load shows “Preview unavailable”. The tool already renders
the result in chat, so the assistant should not add a document mention or duplicate
image there. In channel messages, copy the returned `markdown` verbatim on its own line.
Its `<m-image>` markup preserves dimensions and fits the image within 400 × 400
pixels, so loading it does not change the channel row height. Do not replace it
with a plain Markdown image URL, which loses the dimensions. Agent previews also
reserve space from the returned dimensions, including on image-load failure.
Historical results without dimensions retain their previous rendering.
To verify, delay the image download and compare row bounds before and after load
at desktop and narrow widths; repeat after reopening the conversation.
Earlier generations saved as DSS documents still render their document card
when viewing historical conversations; its preview is a fixed 448×256 frame
(narrower in a narrow pane) with the image fitted inside, never enlarged.
Refused prompts, provider failures, and hosts without a Google Generative AI key
display a failed tool call; the error tells the agent whether to rephrase, retry,
or stop.

Code-mode agents (`ExecuteCode`) and SDK callers reach the same flow through
`macro.images.generate()` (`POST /cognition/images/generate`), which checks the
acting user's AI allowance first (402 when exhausted). Post the result with
`channel.send(text, { images: [image] })`: it arrives as a sized `static/image`
attachment in the attachment grid, not as message markdown.

## Ask AI entry points

**Ask AI** in desktop search (its button, or Cmd+Enter, Ctrl+Enter
elsewhere, even from the search field) and the command menu opens
an agent session. A nonempty search query is sent as the first prompt once the
session is ready. With the Agents workspace enabled, an empty search replaces its
split with the Agents workspace's new-conversation composer; otherwise it opens an
empty session there. Command-menu actions open a new split.

**Ask Macro** and **Chat with Agent** on documents, tasks, PDFs, DOCX files,
code files, images, canvases, spreadsheets, email, channels, calls, and projects,
and the channel message hover menu, open the Agents workspace's new-conversation
composer in a new split, the same centered composer as Home and **Create → Agent**,
with its grouped Auto/Chat/Code switch and unified agent/model selector. Their entity
mention fills the composer as an unsent draft; an Agents split that is already open
returns to its composer with that draft. The mention fills the composer once: after
sending, Back, Forward, or returning to Agents from the dock or sidebar shows the
composer without it, while text still unsent comes back. Spreadsheet mentions retain the current
sheet and selected range; channel-message actions retain the referenced message. On
phones, the channel message long-press drawer offers the same action as **Ask Macro**.
Add a question and press Send to start the conversation. Handoffs that carry hidden
instructions or a fixed model (database chat, booking-link setup, connector import)
still open a bare session directly, as does every action while the Agents workspace
flag is off. These actions do not create legacy cognition chats.

## Dispatching coding agents from chat

Ask a chat agent to delegate a coding task, including the repository and branch
when relevant. The agent uses `ListCodingAgents` to discover your available coding
agents, chooses one using its description and runtime defaults, and calls
`DispatchCodingAgent` with that agent's ID and a self-contained task prompt.
The available-agents tool row expands to show the returned names and descriptions.

A successful dispatch starts a separate coding session and displays its live
Magic Chip directly in the reply, outside collapsed tool groups. The chip follows
the dispatched turn, including progress, output, permission requests, and a linked
pull request. **Open session** opens the coding conversation in another split so
you can follow up there. Reloading the chat restores the same session card.
Failed dispatches do not show a successful session card. If no coding agents are
available, configure one in Agents before retrying.

Code-mode sessions do not get these two tools, nor `CreateAgentSession`. They do the coding work themselves
first and, when asked to hand a task off, run `ExecuteCode`: pick a coding
persona from `macro.agents.coding()` (the same list `ListCodingAgents` returns,
Cursor included once connected) or one of your agents from `macro.agents.list()`,
and start it with `macro.agentSessions.createManaged({ agent, prompt, repoUrl })`,
omitting `agent` for the default persona.

Ask a chat agent what your coding agents need from you and it calls
`ListAgentUpdates` (in code mode, `macro.agentSessions.updates()`, presented
as an `agentUpdates` view): your non-archived coding sessions waiting on a
permission, question, or tool approval, plus sessions running with no activity for 20
minutes (at most 25 sessions; the result says when it was truncated). The
result shows the same live cards as the Agents home, so you answer in place;
agents cannot answer for you. To send a coding agent instructions the chat uses
`ManageAgentSession`, and to recall earlier decisions it searches past agent
conversations with `ContentSearch` and reads them with `ReadAgentSession`.

## Where chats live

The Agents conversation list shows row skeletons after a short delay on first
load. Fetching another page appends three placeholders while existing sessions
remain usable. Wait for named conversation buttons before selecting a session;
the placeholders are decorative and cannot be focused. Reduced motion disables
the shimmer.

- The agent teammates the viewer owns (their creator while still on the team,
  else the team's owner) are listed in Chat's **Macro mates** section (behind
  `enable-agent-teammates`; see [channels.md](channels.md)); the Agents sidebar,
  desktop and phone, shows a **Macro mates** card ("In Chat: <names>") that
  opens Chat with that section open and on screen (its pill on phones), with
  an invite `+` for those who can invite. A viewer with no Macro mates sees
  neither the card nor the section: only an **Invite your first agent** row
  (dashed circle with +) that opens the agent creator, in both views (in the
  All pill on phones, with no Macro mates pill).
  Each row shows the teammate's face with a status badge (working, waiting on
  you, online, setting up, setup failed, offline, no computer), its name, and
  its live status line while working or else the newest DM line. The most
  recently active teammates lead; five show before **N more**. For owners and
  admins a row's ⋯ (on hover or focus; always shown on touch) holds **Remove
  agent**, with the Members confirmation; the row goes and an open DM stays,
  read only. A row opens the teammate's DM as Chat's conversation (a page on
  phones). **Invite agent** (`+`, for admins and owners) opens the agent
  creator there, as a DM under a temporary `agent-draft-` id, with a row at
  the top of the section showing the agent's face and its name as it is typed
  (**New agent** until named) and "Not added yet". Add replaces the creator
  with the agent's DM, and the row then opens that DM until the teammate's own
  row has it. The draft is UI state only, never saved: leaving the creator
  without Add ends it and its row, so do the creator's **Close** (`X`),
  **Cancel**, Escape, clicking outside its card, or the row's X (**Dismiss
  <name>**). The section's count leaves out agents not added yet. Links to
  `/app/agents/dm/<channelId>` (the Members page's invite) still open a DM in
  the Agents main pane, with the teammate's right sidebar.

- If session creation fails, the session view shows **Unable to start this agent**
  with the service's reason. Repository access requires a GitHub connection to
  Macro that covers that repository; connecting only Cursor does not grant Macro
  GitHub access. Cloud agents also need a public agent gateway: Docker-only hostnames
  cannot receive their MCP callbacks. Check the runtime error before retrying, and
  start a new session after correcting its gateway network configuration.

- Open **Go to Agents** → `/app/agents` (`/app/component/agents` remains a compatibility link). The workspace uses one
  sidebar for Chat and Code.
  The desktop footer contains **Agents**, **Routines**, and **Archived**.
  **Agents** opens the same roster as the composer’s **Create agent** action.
  Connections has no desktop footer row; existing links and Settings → Integrations
  still open its MCP integration management.
  Every agent composer's **+** button, including a session opened in a split,
  lists the connected apps with **Add connections** and **Manage connections**.
  Home’s **Connect your tools** and agent replies’ **Connect app** chips open this
  Integrations page. It shows installed tools above the app catalog, with personal Gmail/GitHub account links in a separate section above.
- Ask the agent to connect an MCP server by URL (for example "connect the MCP
  server at https://mcp.example.com/mcp"). It calls **ConnectMcpServer**, which
  adds a public `https` server to Settings → Integrations and renders a **Connected MCP
  server** card; when the server needs a sign-in, the agent asks the user to
  click Connect next to it in Settings → Integrations.

  In a secondary desktop split, the new-conversation page and existing chats show
  one close button beside **Show navigation** while the sidebar is collapsed.
  Verify this below 720px pane width, then expand and collapse navigation and
  check that closing the split works. Mobile **Back to conversations** still
  returns to the conversation list.

  To recreate Slack channels, open **Settings → Integrations → Slack → Import
  channels** (or **Connections → Slack** from the Agents workspace). The card
  appears only for a connected, enabled Pipedream Slack account. Click **Find
  channels** (or **Refresh** on subsequent visits), then wait for discovery and
  member checks to update live. Search by name, purpose, or Slack channel id;
  archived channels stay hidden until **Show archived** is checked. Select
  individual channels or **Select all visible**, then click **Import 1 channel**
  or **Import N channels**.
  Filtering does not clear selections. Rows progress from **Importing…** to an
  **Imported** link; channels already imported by another team member show
  **by a teammate** and cannot be selected again. Imported channels appear under
  **Channels**, with the Slack name and matched Macro teammates. Member counts
  show how many Slack members are on your team; unchecked membership is labeled
  separately. Unmatched members are not invited. Messages, files, private
  channels, and direct messages are not imported, and there is no ongoing sync.
  A failed discovery shows its error and **Retry**; an empty completed discovery
  shows **No public channels found**. If member checks reach their time budget,
  discovered channels remain available with unchecked membership rather than a
  discovery failure. Conversations with unknown visibility are not listed.
  If both Slack connector aliases are connected, the Slack page manages `slack`
  first; `slack_v2` remains a separate row in Connections where it can be disabled
  or disconnected.

  Start a conversation with the desktop sidebar's **New** button or **Create → Agent**.
  The empty composer has no New conversation heading.
  **Waiting on you** appears above the desktop conversation list only while
  sessions await input. Its amber ring identifies the section; its rows use
  blue unread dots and regular-weight titles. Waiting sessions do not repeat in
  **Favorites**, **Open PRs** or **Conversations**. **Favorites** follows Waiting
  on you while any non-waiting favorited conversation is loaded; favoriting or
  unfavoriting a row from its context menu moves it at once, as on the phone
  list. A waiting favorite stays under Waiting on you. Search, filters, and Show hidden routine runs
  apply to every active section.
  **Sort conversations** offers **Last updated** (default) and **Date created**,
  newest first. The server query follows the selected sort. **Filter conversations**
  combines Type, Status, and Pull request filters; choices within a category are
  ORed and categories are ANDed. Sort and filters are remembered per user;
  previously saved grouping is ignored by the redesigned desktop list.
  The phone list's **Group conversations** offers Status (default) and None:
  Needs you and Working show counts above an uncounted Recent, a list that is
  all Recent has no heading, and Archived shows no count.
  With `enable-agent-updates`, **Open PRs** sits between Favorites and
  Conversations, showing non-waiting, non-favorite active coding sessions with
  open or draft PRs; a favorite with an open PR stays in Favorites. Each session
  appears in only one section; disabling Open PRs returns its rows to
  Conversations. All sections follow the selected sort. Pinned rows (Waiting on
  you, Favorites, Open PRs) do not stop pagination from filling Conversations,
  even when their sections are collapsed.
  The section stays hidden when empty.
  Desktop rows are one line: a status glyph, the title, and a PR or branch icon.
  The working glyph is the transcript's rotating five-dot plus; idle is an outline
  ring, unread is blue, and failed is a red five-dot ×. Session titles keep normal
  weight in every state. Home keeps its existing row layout and indicators.
  Rows follow persisted turn updates without a reload.
  On hover or keyboard focus, the selected-sort age overlays the row's right end
  over a matching surface gradient, including its code icon, without changing title truncation.
  Relative units and older dates follow the interface language.
  At rest the age is hidden. The code icon retains its preview and activation target.
  PR previews reuse the existing synced card or its unsynced fallback; a synced
  PR icon opens the PR in Macro (Shift opens a split), while an unresolved PR opens
  GitHub. Branch previews show only the branch and repository, with Copy branch
  name and Open on GitHub. Clicking the branch icon opens its conversation.
  Changing the composer mode does not filter the sidebar.
  Selecting a row opens its own mode; Shift-click opens it in a new split.
  Switching conversations keeps the sidebar mounted (no reload or scroll reset)
  and moves the selection at once. While the next conversation loads, the
  skeleton uses the transcript and composer widths of the session pane.
  Verify by tagging the workspace and row nodes and
  checking they survive the click. Selecting the open conversation again does
  not remount it.
  Switching to **Agents**, **Routines**, or **Archived** changes only the destination,
  never opens a conversation, and retains the shared conversation source. Return to
  Conversations without a list reload or scroll reset. On phones, Conversations
  and Archived retain independent scroll positions through the drawer and Back/Forward.
  Verify each destination after opening a session and after scrolling the list;
  only an explicit conversation selection opens a session.
  Closing a create-agent editor consumes its launch request; returning to the
  roster through history does not reopen the closed editor.
  Right-click (or long-press on mobile) opens the same entity menu as Home:
  Rename, Favorite, Copy link, Share, Archive, Delete, and the other session
  actions. On desktop, **Archived** in the footer opens `/app/agents/archive`, a searchable main-pane
  list with the loaded count, code identity, and archive date. Its single heading stays inside the list content padding, not in a separate workspace header. The phone drawer opens the same durable route with the normal collection heading and independent archive filters. Reload, direct links, and Back/Forward retain the destination; old in-place archive entries migrate without adding a history step. Hover or focus a
  row for **Unarchive** and **More actions**; right-click offers the same actions.
  Unarchive restores the row to the sidebar. Non-action code/date cells open the
  conversation while icons and action buttons retain their own behavior. The
  archived page reads more pages while fewer than 20 matching rows are loaded,
  then pages near the scroll end. Empty results appear only after paging finishes;
  counts describe loaded rows, not a server total. Phone has its own Archived view.
  Conversation-name tooltips appear only when the rendered label is clipped. Each open request checks its current width, so resizing before reopening updates whether the tooltip appears; phone rows do not show hover tooltips.
  Runs of routines with **Show runs in Home and Agents** off (the default) are
  left out until **Show hidden routine runs** is checked in the **Filter
  conversations** menu, which adds it to the count in the filter button and unchecks it with
  **Clear filters**; runs of routines with it on are always listed. Every
  routine run keeps its clock icon in the desktop row. The list starts without
  hidden runs each time the Agents view opens.
- Every agent composer (a session, its split block, Home and new
  conversations, on desktop and phone) shows AI usage beside the model
  control: a ring that fills with the month's usage (Settings → Usage's
  **Monthly limit**), turning warning-colored when a fifth of the allowance
  or less is left to use (the credit balance counts as left, and with
  automatic reload on, below its monthly limit, usage never reads low) and
  failure-colored when usage is out. Its tooltip gives the percentage and the
  reset date; pressing it opens Settings → Usage. While usage is low or out,
  a plain line above the composer (no pill or background, on the phone's
  floating Agents composer too) says "You've used 85% of your monthly limit"
  or "Out of AI credits", with **View usage**. It never wraps: where that
  doesn't fit on one line it says **Low usage** or **Out of usage**, and drops
  **View usage** only when even that doesn't fit beside it. Unlimited
  plans show neither. Usage is live: the server pushes the signed-in user's
  own summary whenever it changes (their own or a teammate's spending on a
  shared team account, credits, billing settings, plan, the month's reset)
  over the `aiUsageUpdates` subscription, and the app reads the summary
  again after the realtime socket reconnects.
- The agent composer's **+ (Add)** menu offers **Add photos**, **Add files**,
  **Add from library** (`@` references), and **Use a skill** (`/`; sessions show
  **Skills & commands**). Desktop uses a scrollable menu; phones use a bottom
  sheet with the same actions. Selecting a reference or skill restores editor
  focus before opening its picker and preserves the existing draft.
  Connected apps open their own connection settings, without inserting a prompt.
  **Add connections** opens Discover; **Manage connections** opens Connected.
  Disabled connections remain available to manage. A partial loading failure
  offers Retry without hiding uploads, references, or skills.
- Skills have a one-line **When to use** description ("Use when …; not …"),
  required in the skill composer (`C K`) under the name and editable under
  the title of an open skill (saves on blur or Enter; an invalid line shows
  an error below it). Owners with the `auto-skills` flag get up to two of
  their skills loaded on their own when a session request matches a
  description; the session view shows nothing for it, and the
  `agent.skill_selection` span says what loaded.
- Empty conversation greetings use Roboto Slab with the Macro mark to the left,
  at weight 390 with softened ink in light mode and 315 in dark mode, including the Chat and Code
  starting headings, legacy Home, and the conversation preview empty state.
  Code uses the wireframe blocks from the loading mark; Chat uses the filled mark.
  The marks crossfade and scale over 300ms on mode changes while the incoming
  mark's three blocks lift and settle in a staggered wave.
- The desktop input uses 28px corners with an 18px horizontal text inset and
  16px top padding when expanded. Light mode uses a faint shadow outline and
  layered outer shadow; dark mode retains the production glass rim and shadow.
  Both modes retain the production composer background.
- Full new-session pages share Home's **Auto / Chat / Code** Tabs and repository row below the composer on desktop and phone, using the same composition, spacing, and alignment. The compact phone list accessory retains its grouped upper drawer. Opening a sent conversation leaves the preflight modes behind. The shared Tabs component owns selection, focus, and touch treatment; verify pointer and keyboard changes on desktop and at 390×844.
  Chat and Code limit the offered agents; the choice
  lasts only while the composer is mounted, and every composer opens in **Auto**. Auto is
  behind the `enable-composer-auto-mode` PostHog flag (Macro employees only), which the
  agent harness checks too; without it the switch is Chat / Code and Auto reads as Chat.
  **Auto** (sparkle, the sidebar's Agents icon) hides the agent, model, effort, and speed controls. On send, the
  input is briefly blocked (“Choosing Chat or Code…”) while `POST /agent-mode-choice` on the
  agent harness asks Cloudflare's Clef Flash whether the prompt needs a coding agent. Code
  starts the user's saved coding default (else the most recently used coding agent, else the first that can start) with the default's model or the agent's own and
  **Auto-detect** for the repository, not the saved default; Chat starts the chat agent with the same
  model Chat mode would use. If no coding agent can start, the prompt goes to Chat
  without asking; any failure or a 3s timeout also falls back to Chat. The session opens
  under Chat or Code like one started from that mode.
  Switching modes preserves the draft and attachments and
  clears the model override from the previous mode. It does not filter
  the conversation sidebar. Session composers start at one line and grow with
  longer prompts or Shift+Enter. Lists, quotes, headings, and other non-paragraph
  blocks expand immediately, even with short text. The editor takes the full width
  and controls move below; returning to a short paragraph restores the compact
  row. Focusing a session input on a phone also expands it. Height changes animate
  over 200ms, with reduced-motion preferences respected. **Agent** and **Send**
  sit inside the input on the right.
  The unified trigger shows its provider or agent icon and name, a Thinking level only when it differs from the model default, and an accent speed glyph for Fast or Ultrafast. An agent's non-default model appears separately in muted text, followed by a pin when kept. Routine configuration always retains its model label.
- **Defaults** (`enable-conversation-defaults`). A user can save one Chat and
  one Code default, each a model (on Macro, or on the row's agent) or an agent
  (which fixes where it runs, on its own model), from Settings → Agents →
  Defaults or from the selector card. A default's model is saved as its
  release channel (`channel:<id>`), so it follows the line's newest release: a
  new conversation starts on the model the channel resolves to then, and the
  Defaults picker leads with the channels (Suggested) under the model each runs
  on now. Only a model outside every channel is saved as its id. A model id
  saved before this (one since retired read through `RETIRED_MODELS` first)
  reads as its channel. New conversations on the Agents
  page, Home, the phone composer and Cmd+K start on the mode's default, and
  replace the remembered last agent, last Macro model and kept pin while one is
  saved; with none saved those still decide. A pick in the selector lasts one
  conversation: after a send the next one starts on the default again. The
  card's last row (new-conversation hosts only, not session composers,
  Cmd+K or routines) reads `Use this for every new chat?` with **Set as
  default** when none is saved, `Your default` with **Change** (Settings →
  Agents → Defaults) on it, and `Default: <name>` with **Use default** and **Set as
  default** after a swap. A default that can't start falls back for the
  conversation and says why under the composer and in the card: an agent
  deleted or unshared (Macro, or the last agent used), an agent whose machine
  or Cursor is unavailable, or a model the catalog no longer lists or the plan
  doesn't include (the agent's own model, with **Upgrade** for a paid model).
  Saving: `GET`/`PUT /agent-defaults` on the agent harness; the selector traces
  it as `agents.model_selector.set_default`.
- When Auto is the selected model, tap its trigger to open the model list directly (the model sheet on phone). Picking a real model restores the card on the next open. Other models open their card first. This behavior is shared by Home, the full and compact Agents composers, and session composers. On desktop the card and model menu open 6px below the trigger, end-aligned, and flip above only when space requires it. Phone popovers and sheets retain their existing placement. Tap the name to reach search, recent agent bubbles, Auto, Recent models, Suggested, and More models. Suggested shows one row per release channel in the catalog, named after its newest model, excludes Auto and Recent, lists every line the catalog has, and hides when empty; a Suggested pick follows the channel to newer releases at send time, and a pick in More models pins that release. A running session stays on its model: on an older release its own row is checked and the channel row offers the newer one. Recent remembers five unique models per signed-in user. See all opens the full existing agent groups. More models opens an in-place complete provider page on desktop and the same pushed page inside the phone sheet. Search covers the full catalog, with matching channel rows first. Desktop search takes focus; ArrowDown/ArrowUp enter matching rows. Escape returns directly to the card, then dismisses it. On desktop, picking returns to the card (a host that opens on the list, Settings → Agents → Defaults, closes instead); on phone it closes the sheet. An agent's Model row opens a separate page without changing the agent: the runtime's release channels under Suggested (Cursor's Opus, Sonnet, Sol, ... under their newest names), then every release grouped by provider. A channel pick checks only its Suggested row and a pinned release only its own row; a search lists the matching channels before the matching releases. A channel the runtime's list cannot resolve, because the list failed to load, does not send. A single-model runtime keeps a fixed row.
  The popover is the card surface, without a second padded frame. Card content has 8px padding on desktop and 12px on phone, with 8px between the name row and fields. The Model-row and Speed controls match the name button's height, horizontal padding, text and icon sizing. Agent Model rows keep a 6px left inset on desktop or 10px on phone and no right inset; Thinking label rows keep the matching inset on both sides; the visible slider spans the content edges, while its own container padding bounds the thumb's travel. The phone thumb retains an invisible 44px hit target. Provider logos sit one spacing step closer to names than Thinking levels, and names and Thinking values share their type size. Desktop selection pages use 400px width and a content-sized, capped scroll region.
  Search is separated from the first section by a parent-owned 24px desktop gap or 16px phone gap. The search input fills its field on desktop and phone with normal text line-height. The phone search row does not initiate sheet dragging, so tapping, focusing, and selecting text keep the sheet open. Empty search shows a centered search icon, **No matches for “query”**, and a **Clear search** pill on every selection page. The pill clears the query and restores field focus; ArrowDown reaches it and Enter activates it. The phone card unmounts while its sheet is open, so keyboard viewport changes cannot reposition a hidden card. Navigation, hidden or detached triggers, outside taps, and Escape dismiss the selector; its portals retain the list composer's expanded interaction state. Open selector controls own keyboard dismissal, so touching their portaled card, sheet, or search does not blur the editor through the composer's outside-touch handler. The composer stays expanded through the closing transition and final focus handoff; afterward it remains expanded only if focus returns inside it. Repository, branch, and Add controls use the same focus-scope lifetime, including overlapping settings handoffs.
  Auto has its own heading-free section between the agents and model groups, including on More models, agent-model pages, and matching search results. Every section groups its heading and rows in one container; parent gaps provide 24px from the agents' names to Auto and 16px between model sections, without child layout margins. Each row in More models carries its provider logo; provider headings are text-only. Agent identities reuse the Agents view's circular, surface-1 avatars with muted glyphs. Returning from a phone sheet waits until its closing focus trap retires before showing the card again.
  The in-memory catalog leads with **Auto**, where automatic routing sorts each
  turn's prompt: hard prompts run on **Opus 5.5**, simple ones on **Gemini 4
  Hydrogen**, and the rest on **GPT-6.2 Sol**. It then offers the closed Anthropic and OpenAI chat
  models; Kimi, DeepSeek, Muse, GLM, Qwen, MiniMax, GPT OSS, and Nemotron
  open-weight models; and Google's **Gemini 4 Hydrogen**. The Anthropic models
  are **Sonnet 5.5**, **Opus 5.5**, and **Haiku 5.5**, and the OpenAI ones **GPT-6
  Astra**, **GPT-6.2 Sol**, and **GPT-6 Luna**; older Claude versions (Sonnet 5,
  Opus 5, Fable 5.1, Haiku 4.5) and GPT versions (GPT-6.1 Sol, GPT-5.6, GPT-5.6
  mini, GPT-5.5, GPT-5 mini) and Gemini 3.8 Flash are not offered. A retired model saved anywhere (an
  agent, a routine step, a remembered choice, a draft, a chat, or a session
  resumed after the change) runs on its replacement: Haiku 4.5 on Haiku 5.5,
  GPT-6.1 Sol, GPT-5.6 and GPT-5.5 on GPT-6.2 Sol, the minis on GPT-6 Luna,
  and Gemini 3.8 Flash on Gemini 4 Hydrogen
  (`ai_chat_core::models::RETIRED_MODELS`, mirrored by the web's
  `RETIRED_MODELS`).
  Selecting a model here selects
  the default runtime and applies that model to the next send, hiding the repository controls while keeping the mode bar visible.
  A model chosen from that catalog is remembered in local storage as the
  default for Macro's in-memory agent until another model entry is picked.
  The built-in Macro agent is the only agent excluded from these sections; its models remain available.
  Unavailable paired agents stay visible with a reason.
  If Macro is unavailable, its catalog stays searchable but
  model choices are disabled in every list. Model discovery uses the
  selected runtime. When Cursor refuses the connected key (a team-owned
  service token, a revoked key), the Cursor submenu says to reconnect with a
  personal or service-account Cursor API key instead of the generic failure.
  Every coding agent shows repository
  controls; chat agents hide those controls but keep the mode bar. Repository/branch overrides are currently applied
  only to Cursor sessions by the create-session API.
  The most recently used supported,
  available agent is selected initially; otherwise Macro is selected.
  Tap the trigger to open the card, then its name to select an agent or model.
  See all opens the complete grouped agent list. Selecting an agent restores its
  kept model, or its default when no model is kept. The card's Model row opens
  that agent's runtime catalog; choosing from Recent, Suggested, or All models
  instead returns to Macro's runtime.
  A check identifies the selected model, including a configured default.
  Escape returns directly to the card, then dismisses it.
  Disconnected Cursor offers **Connect Cursor**, opening Settings → Agents → Machines.
  An unavailable paired machine retains its connection action and Offline badge;
  its Model row lists the catalog the machine last reported, which a release
  channel resolves against and which never retires a kept model.
  On a paired machine, Claude Code's aliases (`opus[1m]`, `sonnet`, `haiku`)
  are the channels' rows and are sent as they are, named for the release
  their description gives ("Opus 5 (1M context)"); `default` is not a
  channel. Codex's slugs (`gpt-6-astra`) follow their channel by version.
  The same badge appears in the `@` menu, where offline agents cannot be mentioned at all
  (clicking or pressing Enter leaves the menu open and inserts nothing).
  The built-in sandbox and paired macrod machines are not offered here.
- With the `enable-agent-updates` flag, the New conversation page shows a stack
  of pending updates from your coding sessions under the composer: one card per
  permission request, question, or tool approval of a blocked session, plus
  sessions running with no activity for 20 minutes. The stack rests collapsed
  (front card plus two peeking) so the page does not scroll; click it or **Show
  all** to unstack. Cards answer in place with the session's own options, and
  every card has **Chat about this** (adds a mention of that session to the
  composer draft) and **Open session**. Answered cards leave once the session
  stops waiting. Check with a coding session blocked on a permission prompt.
- The Agents view's New conversation page shows the Agents `TutorialPill` centered under the composer (from `features/video-tutorials`) once that video is in its catalog (Home's agent input does not).
- Selecting an agent changes the heading: **What should we work on?** for chat
  agents and **What should we build?** for coding agents. The draft stays intact
  when changing agents. Unsent New conversation text and attachments also come
  back after opening a session and returning, the same way channel replies persist
  when switching channels. The phone Agents list's composer and the desktop
  list views' AI input hold that same draft and attachments, so an edit in one
  shows in the other at once: type on the composer page, go Back to the list,
  edit there, and return; neither should show an older version. Home's agent
  input also restores unsent text, under a separate key from the Agents page
  composer. Check the Home path explicitly:
  type a prompt on Home, visit an agent session, then return using the Home sidebar
  button or Back. The Home prompt should remain after returning and after a reload.
  Sending or clearing the input removes only that surface's saved text draft.
  **Create agent** follows the agent and model lists as a right-aligned action,
  sharing their scroll area without a separate footer. It opens the roster on the selected kind's
  tab, where either kind can be created.
- On Home and New conversation, selecting Code expands the input even
  with an empty or short draft. Both pages place the composer above the viewport's
  vertical center. The heading stays anchored while the composer expands downward,
  with model and send controls inside the composer. Only the plus attachment action stays on the left of the bottom row; the right group contains the agent/model selector, dictation, and Send. Home and full new-session views place mode and repository controls together in their shared row below the input. The compact phone list composer keeps grouped modes and repository controls in its upper drawer. Both pickers open standard bottom drawers. Selecting Chat hides repository controls without remounting the editor or losing the draft.
  Reduced-motion preferences disable the expansion animation. **Repository**
  (**Auto-detect** with a GitHub icon unless a default was saved) opens a searchable list:
  **Auto-detect**, then the repositories the signed-in user reaches
  through Macro's GitHub App (`GET /agent-repositories` on the agent harness),
  recently used ones first. **Settings → Agents → Coding sessions → Default
  repository** lets the user save a GitHub repository or **Auto-detect** (the
  initial default). New Code conversations preselect that choice; changing
  the composer picker overrides it for that conversation. The preference is
  saved per user on this device. An inaccessible saved repository falls back
  to Auto-detect.
  Typing filters the list to those reachable repositories. Unlisted GitHub
  URLs and recents the listing no longer carries are not offered. Arrow keys
  move the highlight and Enter or a click picks it; there is no separate
  confirm button. Someone who reaches no repository sees a hint with **Connect
  GitHub**, which opens Settings → Connected. Listed recents are remembered
  per user in local storage and offered first, without changing the saved
  default. Automatic selection always chooses an accessible repository, using
  the most recent accessible session repository when the prompt is ambiguous,
  or the first available repository for users without repository history. Questions
  and investigations also get a repository. With no accessible GitHub repositories,
  starting a coding session fails with a prompt to connect GitHub. Once selected, **Branch** shows the repository's default branch (`main` when it
  has none) and opens a searchable list of that repository's branches
  (`GET /agent-repositories/branches?repoUrl=…` on the agent harness),
  default first. Typing filters the list; an unlisted valid name adds a
  **Use name** row. Arrow keys move the highlight and Enter or a click picks
  it; there is no separate confirm button. Someone whose listing fails sees
  **Retry**. Picking a different repository resets the branch to that
  repository's default. Omitting the branch on the create-session API
  likewise starts on the repository's default branch.
  Both controls open above the footer without clipping. The selections survive
  agent changes and are sent only to coding agents. Cursor honors the explicit
  repository and branch instead of choosing a repository from the prompt;
  the owner must have access through the connected GitHub App.
  Paired macrod agents also receive the repository choice. With native Herdr,
  macrod finds an existing clone or clones it using local Git credentials, then
  creates a worktree from a fresh `origin/main` and opens the session in its own
  Herdr workspace. **Branch** shows `main`
  and cannot be changed for local sessions. The native Claude/Codex TUI remains
  interactive in Herdr, and local turns appear in the Macro transcript.
- Sending starts a session with the chosen agent's configured default model;
  a model selected from its Model row overrides that default for one send.
  Press the pin beside **Model** to keep a non-default choice across sends and
  composer mounts, or press it again to restore one-shot behavior. A new choice
  stays kept while pinned; picking the agent default clears the pin. Kept choices
  are browser-local per account and agent, do not sync across devices, and never
  update the shared agent. Confirmed catalog removal clears an unavailable choice.
  Inline and standalone sessions use the same card-first agent/model selector as
  Home and new conversations. The session host applies model and effort changes;
  new-chat preferences do not overwrite existing session configuration.
  Universal-input AI drafts and routine agent/model targets use the same selector,
  but have no editable Thinking or Speed because those hosts store only a target.
- **Thinking** keeps its custom slider in the card with an accent fill and a neutral unfilled track. Pointer choices commit on release;
  arrow keys, Home, and End commit immediately. Models with at most one effort
  option retain a disabled-looking slot labeled **Not available for this model**.
  Agent cards show Thinking and Speed only when the runtime advertises them;
  Auto has no settings. Thinking label rows use the same inset as Model labels;
  the track itself spans the card content width. **Speed** opens a small menu above its button,
  not a sheet; every tier keeps the same neutral ghost trigger with no selected fill. Fast shows a bolt, and Ultrafast shows a rocket
  only when advertised by the selected model.
- On desktop, chat agents' empty input shows the static hint **Type @ to mention
  docs, people, or channels, / for skills** immediately, without typing or cycling
  through other hints. Clearing a draft restores the same hint.
  Coding agents show **Describe what you want to build**; phones keep the short
  **Message Macro AI** placeholder. Type `@` for
  mentions and `/` for skills and connections. The **Connections** section lists enabled native
  servers and Pipedream connectors, preferring the native connection when both
  provide the same tools. Selecting one inserts its name as plain text
  (`Linear MCP `) to steer the model toward those tools. Loading and failed
  connection reads have distinct states; disabled connections are omitted.
  See the slash menu on [desktop](media/ai-chat/slash-connections-desktop.png)
  and [phone](media/ai-chat/slash-connections-phone.png).

  Check `/` with the Android software keyboard too: the skills menu should open
  and filter while typing, without sending the draft.
- Opening a conversation updates the URL based on that conversation's kind:
  `/app/agents/<id>` for Chat sessions, `/app/coders/<id>` for Code sessions,
  and `/app/agent-chats/<id>` for legacy chats. Reload and back/forward restore
  its mode and conversation. Newly created sessions replace their temporary
  URL with the real id without remounting the composer or adding a temporary
  history step.
- **Agents page** uses the same **Agents** management screen as Settings. Two
  slim strips sit above the list: **Connect Cursor** (**Manage** once connected)
  and **Bring your own agent** (**Set up**, or **Paired** + **Manage** once a
  machine is paired). One **Your agents** list shows Macro, team agents, then
  private agents, each with a TEAM/PRIVATE pill and an "In Macro / In Cursor /
  On your machine · model · channels" subtitle, plus Edit / Delete actions.
  **Add agent**, the setup strips, and Edit replace the list with full pages,
  not dialogs; Back/Cancel returns to the list. Use **Create → Agent** to open a new composer.
  The agent editor has Profile, Instructions, **Where it runs** (In Macro, In
  Cursor, On your machine) and **Who can use it** (Private / Team). The selected
  place opens its Model picker inside its card; On your machine adds a Machine
  picker beside it. In Macro on an Anthropic or OpenAI model also shows an
  optional **Anthropic API key** / **OpenAI API key** field (see
  [agent API keys](#agent-api-keys)). An unconnected Cursor or unpaired machine is disabled with
  **Connect** / **Set up**, which open the setup guide in place and return to the
  editor with that option selected. Mention style, permission requests,
  connections, and channels sit in a collapsed **Advanced** section whose
  description summarizes the current choices.
  **Connect Cursor** is a three-step guide: a screenshot of Cursor's API & SSH
  Keys page with **Open API & SSH Keys** (cursor.com/dashboard/api), an API key
  field focused on open, and a default model picker that enables once the key is
  saved. Connected, the same page shows the saved date, **Disconnect**, and
  **Done**. **Manage** on a paired machine opens **Machines** (Back returns to
  Agents): **Pending requests** (only while access requests wait),
  **Your machines** (every machine you own, offline ones included, connected
  ones first, each with
  **Connected** or **Offline**, **Share**, **Options** and **Remove**),
  **Built-in machines**, and **New machine** (teammates' machines are not
  listed).
  On the desktop app, **Machines** opens with a **This computer** card that sets
  up the bundled macrod daemon in one click: **Set up** detects installed agents,
  then **Set up <agent>** starts, pairs (auto-approved, no code) and creates a
  private `@<agent>` coding agent on it. Before this computer is paired, a
  dismissible **Run agents on this computer** invitation appears above the
  Agents new-conversation and active-session inputs. Clicking it runs the same
  setup in a dialog; dismissing it affects only this desktop installation and
  signed-in user.
  Machines is available on desktop even when the newer Agents view is still
  rolling out. Each paired computer keeps its own machine identity and appears
  separately under Your machines. The manual flow below remains for pairing
  other machines. In the agent form, a machine that is away is labelled
  **· Offline** but stays selectable: binding an agent to a sleeping computer is
  normal.
  On the desktop app with its bundled macrod, **New machine** opens on **This
  computer** (the same one-click setup) with **Connect a different machine** for
  the steps below; elsewhere it shows them directly.
  **New machine** shows three steps: install macrod with the shown `curl … |
  sh` (macOS, Linux) or `irm … | iex` (Windows) command, run `macrod` and
  configure your agent in Quickstart, then enter your pairing
  code and click **Look up**. Review the request and click **Approve** to connect.
  The setup guide contains configuration and pairing screenshots in that order.
  Enter the code from your own terminal, not the example screenshot.
  Run inside a herdr pane, macrod's Quickstart also offers **Claude Code in herdr**
  and **Codex in herdr**: each session of an agent on that machine opens a herdr
  tab in the directory macrod started from, running the real Claude Code or Codex
  TUI. The session page streams its tool calls and replies, and its permission
  prompts appear as approvals. Other runtimes started inside herdr get a live
  view tab per session that can prompt and interrupt it; approvals stay in Macro.
  This works in herdr 0.9 and in the herdr app (herdr-core, which names its `hc` in each terminal's `HC_BIN`),
  where session tabs open in macrod's space. Under herdr-core, Codex reports no
  status, so its permission prompts must be answered in Herdr; see "Herdr
  versions" in `crates/ai/macrod/README.md`.
  Native Herdr sessions offer `/compact`, `/init`, and `/fast` in the slash menu;
  Codex also offers `/ultrafast`. Macro confirms delivery of speed commands;
  check their result and any confirmation in Herdr. For Claude, use `/fast on`
  or `/fast off`, or bare `/fast` to open its native controls. Available speed
  tiers depend on the native agent, model, and account. Claude also offers
  `/effort` with an optional level, `auto`, or `status`. In Codex sessions,
  `/effort` shows the current effort and available choices in Macro. Send
  `/effort high` (or another supported level) to change it and wait for native
  confirmation; `/effort default` restores the model's default. This preserves
  the current model. `/model` still opens the picker in Herdr. Macro's model dropdown
  changes the model of an idle native session after native confirmation and
  displays the model identified by the session (Codex's live footer, or native
  transcript metadata). Unexpected native dialogs must be completed in Herdr.
  When a background command, subagent, or monitor that Claude Code started
  reports back, the reply opens with a quiet one-line row per report, such as
  `Background command "Run tests" completed (exit code 0)`, red when it failed,
  never a prompt bubble of `<task-notification>` XML. Claude still receives the
  full report.
  Native Codex reports effort through its installed catalog and confirms changes
  through the session protocol. Local Herdr changes and `/effort` update that
  reported state. Availability arrives after the first prompt; a startup screen
  temporarily hiding the footer is retried during the turn. Agent cards remain
  name-only; model cards expose advertised effort through Thinking. The selector
  does not list native skills or session-switching commands such as `/resume`.
  For a paired machine's agent configured as a **Chat agent**, mentioning it posts a
  pending reply in the channel thread. Once the turn completes, that same reply
  shows the answer (or a stopped/failed result), even if the session view was
  never opened. Follow-up messages get their own replies. This requires a macrod
  build that sends source message IDs as control action IDs, together with the
  backend external-reply journal; older daemons do not supply that correlation.
  Replies older than 24 hours whose completion callback was lost are recovered
  hourly, plus any recovery backlog. Normal completion handling remains immediate.
  The agent form retains sharing, name, `@tag`, runtime, default model, connections,
  channels, instructions, and permission policy.
  The runtime list uses a styled dropdown button: open the field and choose an
  option (or use arrow keys and Enter). Escape dismisses the menu. Default model
  uses the shared searchable model picker for every runtime, whatever its size.
- **Session**: the header has the sidebar reopen control, a linked PR status chip,
  favorite, Share, and Side panel. The top-left title uses the same provider icon,
  saved-title precedence, and title menu as `/app/agent/<id>`; click the caret
  beside the title for shared block actions such as Rename, Copy link, Favorite,
  and Delete
  (Rename, Copy link, Delete). A metadata strip lists the agent, model,
  repository, and status. Coding sessions also list the harness; in-memory
  chat agents omit that row. Chat and Code session inputs
  use the same growing, initially single-line input with the model selector on
  the right.
  Existing sessions retain their agent and kind; use **Create → Agent** to
  choose another. An unsent message in that session — the text and attached
  files that finished uploading — stays when you leave for a channel, another
  session, or Home and come back, including after reload. Sending or clearing
  the input removes only that session's draft. Stop, queued-message advancement,
  and quoting remain available.
  Archived sessions are read-only: Rename and all message controls are unavailable,
  and an **Unarchive** action replaces the composer at the bottom. Archive /
  Unarchive is also available from the title dropdown. The footer says when the
  session was archived and, if it archived itself, why (its pull requests
  merged, or its machine session closed). For the owner of an unarchived session that has never
  archived itself, the title dropdown also has **Archive when PRs merge** and
  **Archive when session closes** submenus, each with **Use default (On/Off)**,
  **On**, and **Off**; the defaults live in Settings → Agents → **Auto-archive**.
- Touch devices use the new conversation list described above. Touch conversation links open standalone
  agent sessions or legacy chats. A standalone legacy chat is `/app/chat/<uuid>`;
  doc-scoped chat is `/app/md/<doc>/chat/<chat>` (split view).

## Routine run history

On phones, the Routines list uses one navigation island: the shared hamburger
when opened from the Agents drawer, and Back when opened from elsewhere. No
empty title island precedes it. Search and Create Routine actions remain above
its in-page heading and count. Opening a routine replaces them with Back,
the routine title, save status, and its action menu. Overview and Runs tabs remain
in the page below the islands; desktop breadcrumbs and toolbar stay unchanged.

Routine lists summarize multiple triggers as the first trigger followed by `+N`, without dot separators. Search still matches every trigger and its condition; desktop tooltips retain the complete descriptions, and opening the routine exposes every trigger.

A routine's **Runs** tab can contain both legacy chats and agent sessions. Each
row opens the surface created by that run; changing the routine's execution
target does not change older links. Shift-click opens the run in a new split.
Loading metadata affects only its row. Deleted, inaccessible, or missing resources
show **Run unavailable** without a link, including failed preparation that created
no resource. Runs of routines with steps that never reached an agent read **Ran
steps**; a line under each such row lists what every step did. Live pending rows remain neutral; persisted unsuccessful runs keep
the failure-colored timestamp even when their transcript is still available.
A run's detail lists a code step's SDK calls in order, with how each ended
(**Would do** in a dry run)
and how long it took; arguments and results are never shown. Under its title,
a line says what started the run (the schedule and its time zone, the event,
or **Run by** a person), when it was due if it started a minute or more
later, and **since** the previous run's start (**first run** otherwise); an
email, channel or task event adds **Open item**. Each code step has
**Show output**, collapsed by default, with what the step returned as JSON.
Runs recorded before this change have neither, and runs recorded with the
removed tool or decision steps show their outcome without per-step detail.

**Draft it** on a new routine writes code and Ask AI steps. The
scheduler drafts on the server (`POST /scheduled-actions/drafts`, one request
while the button shows **Drafting…**, at most two minutes): the request carries
only the description and settings (time zone, model, decisions, code steps).
First a fast call, billed as the person's automation usage, names the
channels, people, folders, labels, tags, agents and other items the
description refers to; document storage looks those names up as the person
(`POST /search/names`) and settles each on the one item with that name, or
leaves out a name that matches nothing or several items, so the review shows
the normal picker for it. The routine is then written in a hidden agent
session of the in-process Macro agent, as the person, on the model their Ask
AI steps use, billed as agent session usage. It never appears in Home or the
Agents list, notifies nobody, and is deleted when the draft comes back. It is
given the items found and the SDK reference it needs, so it searches for
nothing and writes one program. It creates only what the routine must
reference (such as a database "a new database called Bug log" asks for) and
never does the routine's own work now ("every Monday make a task" makes no
task). It hands the routine back by checking it with `macro.routines.check`
(`POST /scheduled-actions/check`: saving's checks, including the type check
of its code steps together, with nothing saved), naming what it created, and
fixes what the check reports. The last passing check (else the last check) is
the draft: the review lists what was created, from what the session named and
from its recorded activity, under "Created for this routine" or "Created, not
used by this routine" (both stay if the routine isn't saved), a code step that still fails stays in it with its errors listed, and
the routine can't be created until it is drafted again or the step is
removed. Saving checks every id again. The draft also picks the routine's
icon and colour from Macro's icons, which the new routine's page draws in its
header and top bar (else the first trigger's icon) and creating it saves; a
pick naming an icon Macro doesn't have is dropped. An agent that later
changes what the routine does may pick again, but never replaces a look the
owner chose with **Change icon**. A request the gateway
refuses as too large, a timeout and the AI usage limit each show their own
message in the dialog instead of "Couldn’t draft that routine".

With `enable-routine-background-drafts` (PostHog, on in development builds),
Draft it starts the same draft in the background instead
(`POST /scheduled-actions/draft-jobs`), answered once its AI usage is admitted.
The box gives way to the request, three milestones, each with a detail line
under it, and **Cancel draft**: **Looking up what it names**, then what it
found by name (**Found #engineering and your Finance label**, with a line
for any name left for the person, such as "No channel is called #marketing,
so you'll pick one"); **Writing the steps**, then **Wrote 2 steps** with
their titles; **Checking that it runs**, with **Fixing a problem the check
found** while it fixes one. **Cancel draft** puts the request back in the
box. **Close this anytime**: the draft
carries on. While New routine is closed, a **Drafting routine** pill sits at
the bottom right (above the dock on phones) with the current stage, and opens
New routine. A finished draft gets a toast: **Routine draft ready** with
**Review**, or **Couldn’t draft that routine** with the reason and **Edit
request**, which reopens New routine with the request back in the box and the
reason under it. A ready draft waits until it is opened or discarded, also
across reloads and devices, and one left unopened for 7 days is deleted. While
one waits, New routine shows **Your draft is ready** with **Discard** and
**Review**, and closing its toast only closes the toast.
Reloading mid-draft brings the pill back. Off, the dialog waits on the
blocking request as before; older clients keep using it.

Code steps (written by AI through Draft it, CreateRoutine or the starter
templates) open on the routine's Overview as a sentence of what they do,
with each knob in place: values underlined, and what AI decides dotted with a
sparkle. On/off flips in place; every other knob opens an editor (a choice's
options as radios, a number's field with − and + and its range, a text field,
or the question AI is asked) with **Clear**, **Cancel** and **Save**, on touch
too. Only **Save** applies the change: Enter never saves, and **Cancel**, Esc
or a click away drop it. **Clear** empties the field; a value that can't be
empty (a choice, a number, the question) keeps **Save** disabled, with the
reason, until one is entered.
A text knob with no value shows a + and its label (**Not set** under
**Settings**) with a dashed underline, and opens the same editor.
An item the step uses (an entity knob: a channel, document, folder, person,
task, email thread, AI chat, CRM company, CRM contact, project, or database)
shows by its icon and name and opens the same editor around the app's entity
picker, showing only the kinds the knob accepts, email search included when
email threads are one of them (for a database, a searchable list of the
owner's databases). Picking an item only changes the draft, Enter included, and
picking the picked item again keeps it; only **Clear** empties it, keeping
**Save** disabled until one is picked. On touch it
opens a sheet instead, with **Cancel**, **Clear** and **Done**, and only
**Done** applies the pick. One not picked yet, as in a starter, shows the same
+ and its label with a dashed underline. Saving refuses an item the owner
can't open. A run checks each picked item when the first step that uses it
starts; one deleted, trashed or lost by then fails that step with the reason,
before its code runs. On the routine's page such a knob shows
its + and label dashed in red (**Needs a new pick** under **Settings**); its
editor gives the reason and keeps **Save** (**Done** on touch) off until
another item is picked.
Each change saves only that value, never the code. Knobs the sentence
doesn't show are listed under **Settings**; a step without a sentence shows
its summary. **Edit** in a code step's ⋯ menu opens **Change this step**
(Esc or **Cancel** closes it), which takes what to change in words: AI
rewrites the step, keeping its place, output name and values, and
type-checks it with the routine around it. The rewrite shows the sentence
with new words marked, **Rewritten and checked** (or its errors, which block
keeping it), changed values, **Keep**, **Undo** and **Show code changes**;
the step is unchanged until **Keep**. **Show code** in the step's ⋯ menu shows
the code under the sentence; code steps never fold. Under the steps, one box (**Then… say what should happen next**)
adds a step at the end: AI writes it as code whenever code can do it
(sending a message, changing items, with AI judging or writing the text
inside the code) and as Ask AI only for open-ended work such as research,
and a line says which and why, with **Ask AI each run instead** / **Write it once instead**
and **Undo**. A closed step's line reads its sentence with the values
filled in. The starters that sort email, set task priorities and
post updates come from the scheduler as code; where code can't be saved they
start with an Ask AI step instead. When an SDK release
breaks a routine's code and AI's update fails its checks, the routine pauses
and its Overview leads with **Paused: its code needs an update**: the reason,
**Review the update** (each changed step before and after) and **Approve and
resume**, which saves the update, checks it again and turns the routine on.

## Routine run notifications and failures

Every routine run creates one `routine_run_finished` notification for the
owner, "<routine> finished" or "<routine> failed", including runs that fail
before an agent session starts. Routine notifications go to the inbox only:
they never show a toast, browser or desktop alert, or phone push. Opening one
opens the routine. The routine's own agent turn sends no "agent finished"
notification; its questions still notify.

A routine's card on the Routines page reads **Failed <when> · <why>** in failure
color while its latest finished run failed (a red dot and the reason under
Last run in the touch table); a run in progress reads **Running now**, and a
routine that is off reads **Off**. The legacy Agents list shows **Last run
failed** for the same routine. Verify by running a routine whose required app is
disconnected: the card turns **Failed** and a "failed" notification appears in the
inbox without an alert; reconnect and run again: a "finished" notification
appears and the card shows the new run.

## Legacy chats are read-only

Chats from before agent sessions (`/app/chat/<uuid>`) still open and render
their full history, including tool cards, but nothing can be sent to them. The
composer is replaced by a notice headed **Macro Chats are now Agents.**, the
text **This chat is read-only. Continue it in Agents to keep going.**, and a
**Continue in Agents** button that opens
the new-conversation composer with the unsent draft **Continue this chat:** followed by a
mention of the chat; no history is copied into it. A response that was
already streaming when the chat opened shows **Stop** beside it; Ctrl+C also
stops it. Pending email drafts render read-only with **Email not sent**, and
pending calendar events as a **Not created** card, with no send, create, or
cancel controls. Chats cannot be duplicated. Every entry point that used to
create a chat (Home, the list composers, Command K, the create menu, a
folder's create menu) starts an agent conversation instead.

## Start a conversation from a composer

While an answer streams, resolved mention pills should keep their names and
icons instead of flashing back to loading placeholders. Check an answer with
multiple mentions while more text arrives and when generation finishes, in both
chat and agent sessions. A newly encountered mention may load once.

If an agent reply stops inside a Macro mention chip, its unfinished trailing
markup stays hidden after stopping and after reload, on desktop and mobile.
Completed chips, literal tag examples in Markdown code, and the prose before
the unfinished chip remain visible. Verify
with a reply containing a completed mention followed by a partial mention: stop
it, then reload. User-authored markup remains unchanged.

On mobile, only the AI/Agents view has a floating AI composer above the bottom
dock. Its input fills the row with no separate create button. Other views keep
their right-aligned creation action: **+ Email**, **+ Task**, **+ Document**,
**+ Message**, or **+ Event**. Home’s **+ New** unfolds Email, Message, Document,
Event, Task, and More above the button; More opens the full create menu in a glass
bottom sheet. Other views show **+ New** for that full menu.
The composer's compact height is 46px, matching the mobile chrome buttons,
with a paperclip attachment control and centered text and actions. It expands for
longer prompts while focused, including text that wraps without an explicit
line break. Lists, blockquotes, headings, and other non-paragraph blocks also
expand while editing, even when their text is short. Shortening a paragraph
draft or widening the pane restores the compact layout when the text fits
beside its controls. Leaving the AI composer collapses a long draft to
a single-line preview in the accessory row; tapping it expands the same editor
with the full draft intact. Screens with an available composer or reply controls show those
instead; opening mobile search hides those controls, puts category pills above
the results, and keeps the query input in the dock. On Agents,
the AI composer returns with its draft intact when higher-priority controls close.
Other views have no floating AI fallback. Type a
prompt, optionally choose an agent or model or
attach context, and tap **Send** to start an agent session with that prompt.
Enter on the virtual keyboard adds a line to the draft rather than sending it.
The paperclip (**Attach files**) opens the device file chooser directly, including
in the native iPhone app; it does not open a Macro file browser. Select supported
files to upload and attach them, or cancel to return to the unchanged draft.
Existing Macro documents can still be attached through an `@mention`.
On touch devices, the accessory hides whenever an editable field outside its
Ask AI composer is focused, including email recipients, subject, and body fields.
It returns with the same draft when focus leaves that field. While typing in
Ask AI itself, the composer stays above the software keyboard; the list reserves
space for it so its last row remains reachable. This also follows focus when a
hardware keyboard is attached.
The area behind the composer is transparent, without a bottom gradient overlay.
The composer has one editable field. Its placeholder appears only while empty;
placeholder updates and disabled-state changes preserve the editor and draft.

Mobile search uses the dock solely for entity and explicit full-text search;
it has no Ask AI button.

On desktop, list surfaces (Agents, Files, Tasks, Customers, Email) have the
same compact agent composer at the bottom. Type the message and press Enter —
the app starts an agent session and opens it in a split (`/app/agent/<id>`).
`Create` → `Agent`, or keyboard `c`
then `a`, opens `/app/component/agents` with the new-conversation input focused
and ready to type. No session is created until you send a prompt. If Agents is
already open on its roster, the shortcut returns it to the composer; if its
composer already has a draft, that draft stays intact. `C Shift+A` requests a
new split using the standard split-navigation behavior. The shared agent/model
selector and coding repository controls are described above.

## Codex session output

Codex assistant
text appears when the provider supplies a completed message or final snapshot.
Incomplete text fragments are withheld; tool activity and thinking still update
during the turn. Verified Codex PR associations appear as a completed **Found
pull request** activity containing the PR URL, alongside the clickable
PR chip. This reports an existing PR; it does not publish one. Opening a detached
session reads saved history; sending a message reattaches the runtime.
Codex file citations render as inline code with the path and
line range, such as `.gitkeep:1` or `src/main.rs:2-12`; they do not link to a local
file or a guessed remote revision.

## Starting from Home

Home shares new-conversation behavior with the Agents page but preserves its
original layout: track mode tabs and repository/branch controls stay below the
desktop composer. The unified model selector stays inside the composer. Its bottom row keeps only + on the left, with model, dictation,
and Send on the right. Sending stays on Home and opens the new session in Home's detail
pane (`/home/agent/<id>`) with the first prompt shown as sent; its row joins the
top of the Home list once the session is created.
Session creation and prompt delivery use the shared pending-session flow.

## Sharing a chat

A standalone chat (`/app/chat/<uuid>`) has **Share** and **Copy Share Link** in
the desktop header; the same **Share** action is on entity list menus and the
entity sharing shortcut. With several list rows selected, **Share** opens the
bulk dialog in [Entity action dialogs](navigation.md#entity-action-dialogs).
For one chat it opens the same Share dialog (mobile: drawer) as documents:

- People/channels: pick recipients and an access level and send the chat with
  an optional message.
- Link sharing: None / Public / Team link plus an access level.
- **Team access** (owner only, and only when the owner belongs to a team): a
  dropdown with None / View / Comment / Edit that shares the chat directly with
  the owner's whole team. Teammates then open the chat with that level and see
  it under Shared; setting it back to None revokes that access. This is
  independent of the team-scoped link control. Only the chat's actual owner can
  change it; someone with inherited owner access gets a "Failed to change team
  access" toast.

## AI usage limits

Quota admission uses the backend's default-off `ENABLE_AI_USAGE_ENFORCEMENT`
policy once configured by the host; it is independent of environment. Settlement
(credit consumption and automatic credit reloads) is gated by the separate
default-off `ENABLE_AI_USAGE_BILLING` policy, also independent of environment.
With admission enabled, cognition chat
and structured completion return 402 for exhausted allowance or 503 with
`ai_billing_unavailable` when validation is unavailable. Neither starts AI work;
chat admission also precedes chat/message creation. Existing model and chat
permission failures take precedence over quota errors. Retry 503 later rather
than treating it as approval or repeatedly sending the prompt.

Automatic chat naming is admitted independently. If naming is denied or validation
is unavailable, the successful chat continues with its existing/default title.
Settings → Usage is visible for every plan, with its controls and the AI
usage-limit dialog active.
Usage displays the current period as a **Monthly limit** percentage; its info
button explains that AI agent chat and AI document editing count toward the limit.
Model pickers have no usage multipliers. Normal paid-model access rules still
apply. Backend enforcement and credit collection remain independent policies.

Session creation and spending controls also return 402/503 for admission failures.
Waiting prompts are checked again before execution: exhaustion removes rejected
work from the queue and resolves its announced reply as failed, publishing
`agent_session.command_rejected` with the action ID and safe failure details.
Billing unavailability retains waiting work for a later queue-driving event rather
than retrying continuously. Already-running turns are not retroactively cancelled;
Stop/cancel and non-spending controls remain usable. Direct ACP requests receive a
protocol error with a stable `code` and `retryable` flag, not an HTTP status.

A direct AI tool/MCP or AI-edit refusal is a failed tool result even if the outer
transport succeeds. No worker/provider edit should happen after refusal. Ordinary
manual editing, deterministic tools/imports, and the exempt Memory, AiProjection,
CallSummary, Dictation, and ChatRename features are not blocked by quota. Optional naming or
trigger inference may be skipped without blocking successful primary work; it
must not make a fallback model call. Managed sessions use their persisted owner
for quota, not a collaborating sender. Externally funded runtimes skip session
quota, but Macro-funded tools and helpers still check independently.

Every plan includes a monthly AI allowance per seat, measured at provider cost;
paid usage beyond it is billed at a markup. All of the numbers come from Doppler
(`AI_USAGE_FREE_INCLUDED_ALLOWANCE_CENTS`, `AI_USAGE_INCLUDED_ALLOWANCE_CENTS`
for Premium, `AI_USAGE_BUSINESS_INCLUDED_ALLOWANCE_CENTS`,
`AI_USAGE_MAX_INCLUDED_ALLOWANCE_CENTS`, and
`AI_USAGE_OVERAGE_MARKUP_PERCENT`), never from code. When a paid allowance is
used up and no credits or usage billing cover the request, sending a message
answers HTTP 402 and the app opens the **AI usage limit** dialog (title
`You've used this month's included AI`, or the spending-limit / failed-charge
variants). It says when the included AI resets. When the viewer is the payer
on a paid plan, it offers **One-time** and, while Auto-Reload is off or
suspended, **Auto-reload**:

- **One-time** picks a credit pack ($25 / $50 / $100 from the plan catalog) and
  **Buy $25 in credits** charges the card on file right away, closing with an
  `Added $25 in credits. Resend your message.` toast. Team members see it too:
  it charges the team owner's card, shows **Team monthly limit** (`$X of $Y
  left`), and disables packs over what is left. A declined card shows inline;
  the payer gets **Add payment method**, a member is told to ask the owner.
  With no card on file (for example, removed in the billing portal), or a card
  that needs 3-D Secure, nothing is charged: the payer is sent to Stripe
  Checkout for the same pack and returns to the same page (Settings → Usage on
  the web origin from the native app, which opens Stripe in the system
  browser). A member is asked to have the owner add or update the card.
- **Auto-reload** shows the reload (`$25 when below $5`), an editable
  **Monthly limit** prefilled with the plan default ($200 Pro, $1,000 Max; blank
  means no limit), and **Turn on auto-reload**, which enables it in one click.
  Enabling reloads right away when the balance is low; on success the dialog
  closes with an `Auto-reload is on` toast and the user resends. If the card on
  file can't be charged, the button becomes **Add payment method** (Stripe
  billing portal, returning to Settings → Usage).

The primary action uses the black-and-white `primary` Button; **Usage settings** and
**Dismiss** are ghost buttons. Team members who don't pay see `Open usage
settings` only when they cannot buy (no paid, metered plan). Credit purchases and Auto-Reload thresholds also live in
Settings → Usage; subscription changes live in Settings → Billing.

The free plan is a hard cap: when its monthly allowance is used up, requests
answer 402 with code `ai_free_allowance_exhausted`. The dialog title is
`You've used this month's free AI`; it says `Subscribe to a paid plan to keep
going.` and offers `View plans`, which opens Billing. This upgrade path remains
available while the usage summary loads or fails. Free users cannot buy credits
or enable Auto-Reload. Enabling Auto-Reload is how paid payers turn on usage
billing. The cap resets with the UTC calendar month.
Each team seat has its own allowance; unused allowance never moves between
members. The team owner's prepaid credits and usage-billing cap are shared.

AI service clients return typed quota errors without opening UI. Foreground
mutation failures and direct session/edit actions present the shared dialog;
ordinary HTTP failures and background queries do not. Document AI-edit refusals
apply no edits and open this dialog instead of the generic `AI edit failed`
toast.

### Agent API keys

An agent that runs **In Macro** on an Anthropic or OpenAI model can have its own
API key, set in the agent editor under its model: **Anthropic API key** or
**OpenAI API key** (the shared `ApiKeyInput`, which shows a saved key only as
`sk-ant-••••`). Whoever may edit the agent may set or **Remove** its key; a
saved key is never shown again, and removing it does not revoke it at the
provider. The key is saved after the agent (`PUT /auth/agents/{id}/api-key`).

- Every turn of an agent with a usable key runs on it: never admitted against
  or counted toward the person's Macro usage, and recorded against the key
  (`ai_usage.agent_api_key_id`). Such turns skip the quick opening line, which
  runs on Macro's model; tools that call models and context summaries still
  run on Macro's keys and count.
- Only the agent's own sessions spend its key: the owner's for a personal
  agent, a current member's for a team agent. Anyone else's session of it
  runs on their Macro usage.
- The session's model list is the key's provider's models, whatever the
  person's plan, and another provider's model cannot be picked.
- Keys are part of the Premium and Max plans (and enterprise teams), checked
  against the agent's owner: a personal agent's owner, or a team agent's team
  payer. On Free the field is disabled with a note; a key saved before a
  downgrade stays (and can be removed) but the agent runs on Macro usage.
- A key stops counting while the agent no longer fits it (moved to another
  provider's model or another harness); the editor says the saved key isn't
  used, and offers **Remove key** under Where it runs.

### Quota manual checks

Use an isolated local backend with local billing fixtures, not real hosted
accounts. See [quota rollout and coverage](../runbooks/ai-quota-enforcement.md) for setup
and the full matrix. Record both browser behavior and the Network/protocol result;
recognized foreground quota refusals open the shared dialog when the frontend
rollout is active (always in dev and local; flag-controlled in production).

1. With the flag absent/false across all hosts, send a managed session prompt. Confirm ordinary behavior and new uncounted usage rows.
2. With enforcement true and an exhausted paid fixture, select a Macro-funded
   model and send from Home and a doc-scoped agent session. Confirm 402 with
   a stable denial code, no new orphaned session/message/stream, no provider
   work, and usable retry/cancel controls.
   Repeat with unavailable billing: expect 503 `ai_billing_unavailable`, not success
   or repeated automatic sends. Existing permission/model-access errors still win.
3. Start a managed turn while allowed, queue a follow-up, then exhaust the owner
   before dispatch. Check queue removal, the failed announced reply (when present),
   and the matching `agent_session.command_rejected` action ID. Do not expect a
   completed runtime turn for rejected work. During an outage, check that waiting
   work remains without a retry loop and that Stop still works.
4. Invoke AI editing on an editable document and an independent AI tool with the
   exhausted fixture. Confirm failed results and unchanged document content. Check
   the usage-limit dialog opens, with a subscription CTA for Free or a Usage
   settings CTA for paid accounts. Check manual editing and dictation still work. A successful chat whose optional rename
   is refused keeps its existing/default title rather than failing the chat.
5. Set false consistently and restart/redeploy all local processes. Retry refused
   work explicitly and confirm recovery, new uncounted rows, and unchanged counted
   history. Do not erase history to simulate rollback or claim that rollback is a
   quota reset. Check cancellation in both flag states.

For frontend-only checks against dev, use Settings → Usage → **Developer tools**
to open the Free or paid usage-limit dialog directly, then reset the preview. This is
a display override, not a quota change. To test actual refusal handling without
hosted AI spending, intercept only the tested AI request in Chrome DevTools and
return the matching 402 body; restore the response afterward. Backend admission
and settlement tests still require the isolated backend fixtures above.

## Code mode in agent sessions

When the harness has its local Deno runtime configured, the session's `macro_internal`
server exposes `DescribeCodeTools`, `ReadCodeDocs` and `ExecuteCode`. The in-process agent sees
all three schemas on its first model call, without `SearchTools` or `LoadTools`.
For Macro's in-process agent, every conversation turn of a user's session runs
code mode, and needs those three tools: a turn without them fails, with no
direct-tools fallback. Code mode has a smaller direct toolset:
SDK-supported searches, reads, listing, and data operations run through the SDK
(`macro.search`, `macro.workspace`), including AI document and task edits
(`document.edit(instructions)`; `EditDocument` is hidden in code mode) and
canvas reads and edits (`document.canvas()`'s `scene`, `apply`, `edit` and
`render`; `ReadCanvas`, `ApplyCanvasEdits`, `EditCanvas` and `RenderCanvas`
are hidden, and the model sees a render a program returns in
`images: [await canvas.render()]` as an image block; a program's
render or generated image shows in the reply through the image's
`toMarkdown()` `<m-image>` line, since a document mention of a static file id
reads "Deleted", and `canvas.webUrl()` links `/app/canvas/<id>`),
native spreadsheets (`macro.documents.spreadsheet(document)` reads, calculates
and applies edit batches; `ReadSpreadsheet`, `CalculateSpreadsheet` and
`EditSpreadsheet` are hidden in code mode), and
results are presented with `execution.views.present`. The legacy
chat and workspace SDK namespaces are excluded from agent documentation. Methods
routed through the SDK are absent from direct schemas, `SearchTools`, and `LoadTools`;
they remain discoverable through `DescribeCodeTools`. User-review
tools, `AskUser`, connector discovery, and tool loading for connected apps retain their direct lifecycle. Connected
third-party MCP tools remain available.

Sessions without a user owner can't run in-process turns at all.
Summary/compaction calls advertise no tools. The mode
controls presentation, not authorization; SDK requests retain normal user
permissions, and issuing the run credential requires execution approval.
External coding harnesses keep their own tool selection. A runner that fails
after its tools were advertised still produces an execution failure, not an
automatic retry through a direct tool.

CRM contribution rules use `macro.crm.emailPrivacy`, discovered under the
`crmEmailPrivacy` code-mode category. The agent reads `get()`,
validates selectors with `validateRules`, then directly activates an intended
replacement with `replaceRules` and that exact policy token plus a unique
idempotency key. No separate member confirmation is required. The server still
refuses restricted credentials and unavailable rollout gates; CRM viewing
permission is separate from these own-member controls. A conflict requires
inspection and a new decision, never an automatic refresh and retry.
Validation and replacement share a live-expansion resource check. A named limit
error refuses activation and leaves the current policy unchanged; narrow the
rules before retrying. Validation does not reserve capacity, so replacement can
still refuse after live data changes. Later growth can make a Team email read
fail with a named resource limit instead of returning an incomplete feed;
withdrawal stays available. Do not describe validation as a permanent guarantee
that a live rule will fit.

The agent explains that a matching participant shares the whole past/future
thread; contact/company selectors follow live records, all exclusions win, and
narrowing leaves CRM records in place. Another member's eligible copy remains
independent. `settings()` / `excludedThreads()` inspect exclusions. Count previews
are optional and bounded: only complete counts are exact, partial counts are
lower bounds, and stale/cancelled results are not current estimates. `history()`
shows verified provenance and saved definitions. `withdraw` uses the current
policy observation; legacy members without a token retain `setConsent(false)`.
These SDK methods do not imply that the rollout is enabled or a rule editor is
available in Settings.

Team and referral invites exist only in the SDK: `team.invite(emails)` on
`macro.teams.current()` (resolves `false` when every address was already a
member or invited), `team.invites()` and `invite.revoke()` for team admins, and
`macro.referrals.link()` / `macro.referrals.invite(email)`. Invites send email
immediately, with no review card, so test them on a team and addresses you
control. The standard toolset and the standard MCP have no direct tool for
either.

Ask the agent to discover SDK entities and write a TypeScript module exporting
`async function main({macro, session, execution}: CodeContext)`. The harness
type-checks it against the SDK first; a program with type errors never runs,
and its `ExecuteCode` result is the checker's errors (`at main.ts:<line>:<column>`).
These are actual public SDK
handles; for example, `macro.documents.search(...)` is an async iterator and
`await document.content()` fetches a document as Macro's internal Markdown, with
chips, tables and other rich content as `<m-*>` tags. To write text back, the
agent reads it with `contentWithRevision()` and keeps the tags intact. Use the
direct `ListEntities` tool
for workspace feeds with type, time, task, tag, mailbox, and sorting filters.
Return plain JSON
in `{data}`. The optional `reviews` array contains saved review references and
defaults to `[]` when omitted. Loops, early breaks and bounded parallel
promises are supported. Preserve the user's source filters, source IDs, errors,
and coverage limits; stopping a paginated iterator does not prove exhaustiveness.

The transcript never shows that code mode exists: no program, source, raw
returned JSON, or code-mode wording. An `ExecuteCode` call joins the tool group
of its turn segment and shows only its observed SDK operations, each a compact
row (label plus status) counted as one step; `SearchTools`, `LoadTools`,
`DescribeCodeTools` and `ReadCodeDocs` are hidden and not counted. A group
never opens on its own. The finished row counts every step alike (**Used 6
tools**), and the expanded list shows a failed, timed out, or cancelled step
like any other: the transcript never names a tool failure, and the agent
explains one in its reply. A program that failed before reporting a step is
one step. While the program runs, the group's live line names its observed
operations; a program that fails or stops without naming one leaves the line
on the step before it. There is no
separate API-call count wrapper or per-label aggregation once activity is
available. Activity refreshes about once per second while a run is active,
survives reload, and is capped at the first 128 requests. These are advisory
observations, not confirmation that a user approved an action. Results appear in
the agent's answer or dedicated review components. Desktop email drafts keep Cc/Bcc controls beside To;
the sender row appears only when it has a sender address, inbox picker, or notice.
Inline email drafts on phones use normal card padding without reserving a page-header gap.
Source remains in saved execution records and
local DevTools for debugging. Pure JavaScript, template rendering, raw fetches,
and ongoing SSE messages do not produce generated SDK operation events.

When ExecuteCode explicitly selects the session owner’s account in a turn
prompted by someone else, the existing owner-approval card asks to “run potentially sensitive tools with your access.”
It offers Approve, Decline and, for a named requester, Always allow; the card
does not display source code. Executions acting as the verified requester do not need this extra approval.

Every code-mode turn receives the compact entity catalog. Jev can load the
indexes of relevant entities before generation, with a one-second deadline and
catalog-only fallback. An entity index lists each class (with its `macro.*`
accessor and fields), each method with its signature and first sentence, and
each type, by symbol (`TaskNamespace.create`, `Task`, `storage.Message`). For workspace overviews, the agent samples relevant categories in
parallel; it reports sampled coverage rather than treating a mixed recent page
as the whole workspace. `DescribeCodeTools` takes entity names (such as `documents`, `email`,
`ai`, `agentSessions`) and guide topics (`examples`, `search`, `ai`, `templates`).
Names return those entities' indexes. It also takes a `task`: the same Jev
selection runs over that text and returns every relevant entity index within a
32 KiB budget, naming entities omitted for size. `ReadCodeDocs` takes up to ten
symbols and returns each one's TypeDoc reference (signature, parameters, option
fields, return type) within a 32 KiB budget; references name other symbols in
backticks, which read the same way. The agent reads the symbols a program uses,
together, before writing it. There is no runtime `sdk.help` or
`sdk.ToolName` proxy. The actual SDK exposes `macro.ai.structuredCompletion` and
`macro.ai.decide`; Handlebars is imported from `handlebars`. Edit a document or task
body with `document.edit(instructions)`, and a canvas through `document.canvas()`.

The harness spawns a fresh Deno process for each execution. Dependencies are
bundled at build time; no package downloads happen in a run, and Deno strips
the types. The process receives a short-lived normal user token after any required
approval for the selected account. SDK methods make HTTP requests to configured Macro
service hosts using normal API authorization. The token also signs the session's
agent identity: SDK messages show that agent as sender and the selected acting user in the
`from` pill. Ordinary user tokens have no agent attribution; client headers and
message bodies cannot choose it. Other SDK endpoints authenticate the selected account
as a user. There is no runner service,
WebSocket bridge, or per-API-call approval callback. Eight executions may run
per harness process, with sixteen queued; public MCP runs have their own budget. Network hosts, process lifetime, output and memory are
bounded; filesystem writes, arbitrary imports and subprocesses are denied.
The token expires after issuance; process exit does not revoke it early.

Inline channel and discussion steps show the observed SDK operation names while
code runs, using the same execution journal as the full session view. The final
tool receipt carries those operations into the shared fold, so posted step
snapshots retain the names and outcomes without exposing source or returned JSON.
A code run without observed SDK requests reads only as how far it got:
**Working on it** or **Finished a step**; one that failed or was interrupted
without naming a step is left out of the line and the summary.
People never see that the agent works in code: no surface names `ExecuteCode`,
shows a program or its JSON, or words a step as code, scripts, the SDK or
requests. `DescribeCodeTools`, `ReadCodeDocs`, `SearchTools` and `LoadTools`
calls render nothing in the session view or chat and are not channel steps;
the live status line and the agent's own instructions avoid the same words.
Unfinished requests are shown as interrupted, never as confirmed successes. Code
that creates a saved review immediately emits a separate completed **PresentReview**
ACP call.
Its card can appear before the program finishes and stays editable afterwards.
Presentation means “Presented to the user,” not approved or sent. After
presenting, the agent asks “Should I kick it off?”, unless the user said not
to send it yet or it is an import plan still being made (then it says to approve
it on the card once it is ready); when the person whose
account the review uses answers yes, it submits the review with
**DecideReview**, and the card then reads “Started by the agent at your
request”. The HTTP review decision endpoint requires direct user authentication;
agent runs receive 403 for edits, submissions, and dismissals before their
request body is decoded. The separate **DecideReview** chat tool keeps its
existing user-prompted-turn checks, and refuses in a turn a program or a
routine started. SDK operation
activity reports request outcomes, without storing request arguments or response
bodies. The execution journal retains source, status and final JSON/error;
completed API writes are not rolled back after failure or cancellation.
`execution_id` is optional: without one the server assigns an ID. If a
requested ID is already taken (another session's record, or a different
source, actor or turn in this one), the program also runs under a fresh
server-minted ID. The receipt always reports the ID used; the card follows the
receipt and never displays another program's saved results.
An unfinished saved record is explicitly labeled as an unconfirmed outcome on
reads and retries. It may still be running or have been interrupted; reading or
retrying its ID does not replay the program or infer which writes completed.

In a local development build, open Browser DevTools → Console and filter for
`[Code mode]`. Each displayed execution logs its source and session/execution IDs
once the full call input arrives. Reopening a session may log historical code
again. Production builds do not print these console entries. Never log or return
the execution's token.

For local verification, run the harness with a configured Deno runner; without
one, a user's conversation turns fail. Supported
operations should move to code while unsupported creation, skill discovery,
editing and interactive tools remain direct. Ask for a document lookup without
mentioning tools; inspect its source and result, reload, and verify persistence.
Then create an email draft stack without sending
mail. Verify the card arrives before a deliberately delayed program returns,
that chat remains usable, and that edits survive navigation and reload. Submit
a question and confirm its outcome enters the existing session queue. Stop an
execution and verify its saved status does not claim unfinished work succeeded.

For AI and templates, use the documented actual SDK methods with supplied fixture
text, bounded parallel Jev classifications and a local Handlebars import. Check
probabilities and per-item errors rather than assuming every branch succeeded.
Check an AI edit separately with `document.edit(instructions)`: it returns the
new revision and web URL; read `content()` to see what changed. Already dispatched
provider usage and completed writes may remain after cancellation.

## Code mode on the public MCP

The public workspace MCP (`mcp-server[-dev].macro.com`) runs code mode for every
client but ChatGPT (whose plugin directory refuses generic executors) wherever
the harness can run code. Those clients see only
`ExecuteCode`, `DescribeCodeTools` and `ReadCodeDocs` on `tools/list` — not the
individual Macro tools — and the server instructions tell the client to call
`DescribeCodeTools` with a `task`, then `ReadCodeDocs` for the symbols it uses,
before writing a program. Programs are type-checked TypeScript exporting
`async function main({macro}: CodeContext)` and
return exactly `{data}` (an empty `reviews: []` is dropped). There is no
session, execution journal, review stack or `execution_id`; the receipt carries
status, observed SDK activity, result and error. Runs act as the user with no
agent attribution and no owner approval card: the MCP client asks before each
tool call. SDK writes, including email sends, take effect immediately. A native
tool called by name is refused in code mode; ChatGPT, which gets the direct
tools, still calls them. Public runs use
their own Deno budget (four running, eight queued per replica) so external
traffic cannot take agent sessions' slots. Agent-session code mode is
unchanged: it still keeps a reduced direct toolset for search, document
editing, and other work outside the SDK.

To verify locally, run Claude Code against the stack's MCP with
`tooling/scripts/claude-local-mcp.sh --instance <name> --email <email>`. It mints
a local token for an existing user and passes only the Macro MCP; its
`tools/list` should be the three code-mode tools.

## Start a doc-scoped chat

Open a doc → side panel `Actions` → `Ask Macro`. Opens an agent session with the
document already mentioned as context (a link chip in the composer). The mention
is an unsent draft: add a question, then Send.

## Composer anatomy (a11y)

On pointer devices, AI chat (including Home and doc-scoped chat) and agent
session composers have a **Start dictation** microphone beside Send. Touch
devices omit it because their keyboards already dictate. It records in memory
and uploads to the authenticated `/dictation/transcribe` storage endpoint only
on confirmation.
Whisper is available on all plans without consuming chat credits; its server
credential is never exposed to the browser. Unsupported recording environments
show a disabled microphone. Every supported browser uses Whisper; there are
no browser speech-recognition or language-pack installation flows.

While dictating, a row covers the composer: **Cancel dictation** where + was,
an Aa mark, a scrolling microphone-volume timeline, the elapsed time, and **Use
dictation** drawn like Send. The row takes focus, so Enter or Space confirms and
Escape cancels at every step. Cancel preserves the original draft.
Bars sample microphone volume on a fixed timer (every 80ms), independent of recording chunks: silence stays dotted, louder speech
creates taller bars, and earlier levels move left without changing height.
Volume analysis stays on-device and stops on confirm, cancel, error, or close.
Use dictation stops recording, waits for Whisper, and appends plain text to
the draft without sending it. Existing rich text and attachments remain intact.
If the browser stops listening at the limit, the row says **Limit reached** and
waits for confirmation. While **Transcribing…**, the checkmark shows a spinner
and Cancel remains available. A failed transcription is stated in the row and
the checkmark becomes **Try transcribing again**. No provider name or
transcription hint appears below the composer; notes there (no speech, a
capture failure) clear after a few seconds or when the draft changes.
Starting dictation in another composer releases the previous session without
moving focus back to it. Closing the composer releases the microphone. Capture failures
appear below the composer.

Whisper dictation supports WebM, MP4, and Ogg recording depending on browser.
Recordings stop just before five minutes or near 8 MB and wait for confirmation.
Cancel discards the recording; cancel during transcription aborts the request and
ignores any late result. If the service is temporarily at capacity, the composer
stays in **Transcribing…** while TanStack retries up to twice with exponential backoff,
jitter, and the server's `Retry-After` delay. Cancel also cancels these retries.
Other failures keep the recording in memory for an explicit retry. No audio or transcript is stored in the query cache or persisted by the dictation
endpoint. Provider diagnostics exclude response content. The server detects
the audio container and inspects its duration before contacting OpenAI, requires a
signed-in user (bots and internal callers are refused), and rate limits each
user to 60 attempts per hour (failed requests and retries count). Hourly limits
show “Dictation limit reached. Please try again later.” and are not automatically retried.
The backend records provider-reported audio seconds in the shared AI usage system
and uses Whisper's per-minute model pricing without charging user credits.
A model set through `WHISPER_MODEL` needs its own `ai_pricing` row keyed by the bare model id, without any `provider/` prefix. Otherwise its usage is recorded unpriced.

Desktop composer and conversation body text use 15px type. Mobile keeps its
existing text sizing.

- Contenteditable composer (placeholder `Ask AI, @mention anything` / `Describe the edit…`).
- Model picker button showing the current model (e.g. `Gemini 4 Hydrogen`). Paid plans list
  `Sonnet 5.5`, `Opus 5.5`, `Haiku 5.5`, `GPT-6 Astra`, `GPT-6.2 Sol`, `GPT-6 Luna`,
  and `Gemini 4 Hydrogen`;
  in dev, heavy models carry a `2.5× usage` / `5× usage` hint.
  On the free plan everything but `Gemini 4 Hydrogen` is
  dimmed with a lock and opens the `Smart models are premium` paywall when clicked.
- `Send` button (disabled when empty). While streaming it becomes `Stop generating`.

On desktop, production AI, new agent, and channel composers use 28px circular
send/stop buttons with a neutral contrast fill (white in dark themes). The outer
corner radius is 22px, matching the 14px button radius plus its 8px inset.
Expanded/multiline desktop AI text gets an extra 8px of left padding; toolbar
positions and single-line text spacing stay the same. Desktop composers have
an additional 2px of space below them; mobile dock spacing is unchanged.

On mobile the production AI, new agent, and channel composers share rounded
glass chrome, text padding, and a footer toolbar with a circular Send button.
The production AI composer has an `Attach files` paperclip, `Ask AI…` placeholder,
and compact model picker. On desktop, `Attach files` opens the file picker directly; use `@` to reference existing workspace items. Both AI systems keep model selection in the toolbar
and expand with longer drafts. The new agent editor supports context via `@`
mentions; its existing attachment capabilities are unchanged. Stop and queued
message controls remain available.

User messages in both AI systems appear in right-aligned bubbles with rounded
corners, including on mobile. In dark mode, their fill and text follow the active
theme; Macro Dark uses a dark gray fill and white text. Long prompts wrap within the bubble;
production chat retains its Show more/Show less and editing controls.

## Waiting for a response

On desktop, email drafts embedded in chat use the same rounded, elevated surface
as email blocks: an opaque background, subtle border and shadow, and a raised
rim in dark mode. The recipients, subject, body, and send controls stay inside
that card. Touch-device styling is unchanged.

A drafted email can carry attachments. The agent attaches uploaded Macro files
(PDFs, images, spreadsheets, Word documents; a Word document is attached as its
PDF rendering) through `SendEmail`'s `attachments`, and each appears as a
removable file pill under the body once its name resolves. The card's paperclip
`Attach` control and dropping files onto the body add more: each file is first
uploaded as a Macro document, shown as a pill while it uploads, and `Send email`
stays disabled until every upload finishes. Macro-native documents written in the
editor have no file and cannot be attached; the send reports which document
could not be attached. Attachments together may total the sending inbox's limit
(18 MB on Gmail, 25 MB on Outlook): a picked or dropped file that would pass it
opens the same confirmation as the email composer, offering to upload it to Macro and link it from the body as a public
view-only document instead; Cancel adds nothing, and files that fit still
attach. The sent and saved-draft rows read `with N attachments`, and the
expanded sent card shows the pills read-only.

A legacy chat whose reply was still streaming when it opened shows **Stop** in
its read-only notice until the stream ends; poll for that button disappearing
with `evaluate_script`. Do not wait on response text: the page displays
`Time to first token: N s` and doc content that easily false-matches `wait_for` patterns.
Each finished assistant message in a legacy chat has `Edit assistant response in Notes` and
`Copy assistant response` buttons; tool-use turns render as an expandable `N steps` button.

The agent has workspace tools (it can list your documents, read channels, create tasks,
list, create, and update projects (initiatives in the API) and move tasks in or out of them,
render `displayResults` views).

When explicitly asked, the agent uses `Comment` to start a Discussion comment on an
item, addressed by `entityType` and `entityId` (a `document`, which includes tasks and
PDFs, an `initiative`, which is a Tasks project, a `crm_company` or a `crm_contact`),
or to reply with `threadId` alone: a thread id is enough to find its item. It reads any
item's threads with `ReadDiscussion`, and edits, deletes and resolves comments by their
ids with `EditComment`, `DeleteComment` and `ResolveComment`. For a document,
`ReadContent` returns the same threads with the content. A reply row reads **Replied to
a comment on** (or **Commented on** for a new Discussion comment) followed by the item,
and expands to the posted text; a resolve row reads **Resolved** or **Reopened a comment
on** the item. Asked to comment on part of a markdown document, the agent uses
`CommentOnText` with `quote` (`occurrence` picks a repeated passage): the row reads
**Commented on text in** the document and expands to the quoted text and the comment,
and the passage is highlighted in the document with the comment floating beside it.
A passage that is missing, spans blocks, or repeats with no occurrence chosen is
refused with no highlight left behind. The comment is posted as the agent with a
**from <user>** pill, and needs the user's comment access to the document.

Project rows include **Find projects**, **Read project**, **Create project <name>**,
**Update project**, **Add N tasks to project**, and **Remove N tasks from project**.
The assignment and removal rows show a task count; the caret expands each task id
and its outcome, with the full response available under **Result data**. Assignment
outcomes are **assigned**, **moved**, **not a task**, **not found**, or
**skipped no permission**. Removal outcomes are **unassigned** or **not assigned**;
a task in a different project is left unchanged. Both actions require edit access
to the project and each task. Removal stops on access or service failures, so
previous tasks in the same batch may already have been removed.

## Agent sessions asking a question

For manual testing on local or deployed development environments, send
`/ask <question>` for free text or `/ask <question> | option | option` for a
single choice. This shortcut bypasses the model. It is disabled in production,
where the text is an ordinary prompt; the model's `AskUser` tool and user-tool
review remain independent of this development setting.

An agent session (the `/app/channel/<channel>/agent/<session>` pane) can pause its turn to
ask you something. A card titled `<bot> is asking`, with the status `Waiting for you` under
the title, appears in the transcript, and the notice `The agent is waiting for your answer above; Skip lets it continue without one`
sits over the composer. The same card shows in a channel reply's live tail under the agent's
typing row. Forms have one control per field (radios for a choice, a `Type your own answer`
row when the agent allows a custom answer, checkboxes for multi-select, text/number inputs).
The footer has `Skip` on the left (it declines, and the agent continues without an
answer) and `Submit` on the right. There is no Cancel: stopping the agent is the
composer's `Stop`. Submit is disabled until every required question has an answer. A skipped native question reaches the agent as `skipped`. A link
request shows the target host and URL with an `Open` button that only opens a new tab after
you click it. An email draft under review has `Skip` under the composer. Once resolved the card
collapses to `Question · <text>` with `Answered` / `Skipped` / `Cancelled` on the right and
the agent continues. Messages typed while a question is open queue behind it; the composer's `Stop`
square cancels the question and the turn. A directly authenticated user with
edit access to the session may answer; agent runs and runtimes cannot answer
questions or permission requests, even using a user's credentials. Viewers see
the form locked with `Waiting for an editor` and `Only people who can edit this session can
answer.`, on the session and in the channel tail alike. The owner and everyone
who has prompted or answered the session also receive an `agent_session_waiting_for_input`
notification (inbox, browser, and iOS push) when the question is asked; it stays until
marked done.

## Notification settings for one agent session

Behind `enable-agent-session-notification-settings` (locally, set in the
stack's flagPig dashboard), a session's
entity menu (right-click its row in the Agents list or Home, or the open
session's title menu caret) has **Notification settings**, in a group of its
own between separators, with the current choice under its name. On a phone the
row's long-press sheet and the session title menu drill into the same choices,
with the current choice at the end of the row. It is one choice, for you alone:

- **Everything** (the default): turn ends (`agent_session_settled`), questions
  (`agent_session_waiting_for_input`, which includes tool calls held for your
  approval) and pings that link to the session.
- **Only when it needs me**: questions and pings, no turn ends.
- **Custom settings…**: a dialog (on a phone, a page of toggling rows) with
  **Finished a turn**, **Waiting for input** and **Pings**; the choice reads
  Custom whenever the boxes match no preset.
- **Nothing**: no notifications from the session, with no duration.

Settings only narrow what notifies: a type off in Settings → Notifications
stays off, and agent sessions have no Mute entry. Other sessions, and other
people's notifications from this one, are unaffected. To verify, choose **Only
when it needs me** on a session, prompt it and let the turn end: no `agent_session_settled` row reaches the inbox, while an
`/ask` question in the same session still does. The choice is stored on the
server (`GET /notification_settings/agent_sessions` lists them, `PUT
/notification_settings/agent_sessions/{session_id}` sets one, for a session
you can see; any other answers 404), so it shows the same after a reload or on
another device. The entry stays disabled while the settings load or while a
change from any menu is saving. Programs read and set it with
`AgentSession.notificationSettings()` and `setNotificationSettings()`.

## Tool calls waiting for the session owner

Account-using session tools require an explicit `acting_as` choice. The agent
prefers `requester`, the authenticated person behind the current turn. `owner`
selects the session owner's account. A call needs the existing owner-approval
card only when its selected account differs from the requester. Choosing the
requester's account uses their permissions and connections directly; missing
connections produce a connect chip rather than falling back to the owner.
Custom MCP setup/reconnect uses Agents → Connections. Public lookups
(`WebSearch`, `WebFetch`, `SelfKnowledge`) need no account selection or approval.
System turns and bots without an acting human have no requester account.

The configured tool catalog remains the session owner's catalog in this version;
requester-only integrations are not discovered automatically. The selector covers
executable tools; non-tool MCP protocol methods retain their existing proxy
behavior. Model-provider credentials, repository/git access, previews, billing,
and memory retain their
existing session identities. ExecuteCode chooses one account for every SDK call
in that execution. It must echo the server-issued `turn_id` from its originating
prompt; delayed calls cannot adopt a newer requester’s turn. Retrying an execution ID returns the saved receipt only for the same source, actor
selection, and original turn; any other reuse runs as a new execution under a fresh ID.

When another person requests owner access, the session view shows what the agent
wants to do. The owner sees `Approval needed` with `Decline`, `Always allow`, and
`Approve`; others see `Waiting for <owner> to approve` and editors may cancel.
`Always allow` retains its existing scope: the named requester’s same Macro tool,
or all tools of the connected app, for this session. It does not change which
account a call selects. Declined, cancelled, expired, or superseded calls do not
run. Agent runs receive 403 for `approve` and `approve_and_remember`, including
when they use the owner's credentials; deny and cancel remain available under
the existing owner and edit-access checks. The Magic Chip reads `Waiting for
approval` while a call is held.

Email/calendar reviews separately retain the account selected at creation. Only
that account, with session edit access, may edit or submit those drafts. Older
reviews without an acting account use the session owner. Draft confirmation still
applies even when no extra cross-account approval was needed. Changing tool
credentials does not remove private results already in the conversation; the
agent is instructed not to disclose another person’s earlier private results.

## Forms authoring and sharing

With Forms enabled, ask the agent to create a complete form, including ordered
sections and qualification gates. Creation starts closed and members-only.
The expandable tool result shows the saved questions, builder link, respondent
link, and actual response availability. Edits use granular CRDT updates
to preserve unrelated human changes. Partial outcomes have recovery guidance;
a link by itself is not a completed or open form.

`SetFormAccess` executes immediately for the form owner, using the same settings
and channel-sharing services as the browser. There is no custom review card.
Channel Edit also grants access to the entire response database. Settings and
channel grants are separate writes; inspect any partial outcome before retrying.
See [Forms](forms.md#forms-through-the-ai-tools) for gates, booking link reveal,
supported edits and retry behavior.

## In channels

Mention `@Macro` in any channel message to open an **agent session** — a
dedicated transcript at `/app/agent/<uuid>` whose replies also stream back into the thread.
`@cursor` opens a session. Macro Coding Agent (`@coder`) is unavailable in mention
suggestions. There is only ever one Macro entry in the mention menu.

## Agent sessions

An open floating details panel stays open
when the transcript is clicked in panes at least 900px wide. The transcript and
composer clear its width, and the panel's open state is remembered. In narrower
panes, clicking outside the panel closes it.

An agent session is `/app/agent/<uuid>`. The composer placeholder is
**`Message the agent, @mention anything`**. Creating one (`c` then `a` with search mode off, or
`Create` → `Agent`) leaves that composer focused. Type `/` to
open sections for **Skills**, **Connections**, **Pull requests**, and **Commands**.
Skills are available even before the connected agent advertises commands.
Select a skill to insert its mention, a connection to name it as text, a pull
request to reference it, or a harness command to insert `/name` as text. Search filters all sections; arrow keys move across
sections and Enter selects the highlighted item. Saved skills have an **Edit**
button that opens their document editor; skills you own also have **Delete**,
which opens the usual deletion confirmation. Built-in skills have no edit or
delete controls. **New skill** creates a skill and inserts its mention. Type `@` to insert the same mention chips
used in chat and channels; they serialize as mention-chip tags in the prompt
the agent sees (`<m-document-mention>` for docs/channels/chats/tasks/emails/calendar
events/skills, `<m-date-mention>` for a day or time, `<m-agent-session-mention>`
for an agent session, `<m-user-mention>` for a person, `<m-theme-mention>` for a
clickable color theme, and the other chip tags).
Clicking a chip while it still sits in the composer (Home, the Agents page, or
an agent session) opens the mentioned item in a new split and leaves the draft
and caret untouched; it does not send anything.
Agent replies that emit those tags render as clickable chips in the
transcript (and in the originating channel thread). An agent-session chip with
`"expanded":true` renders as the Magic Chip card that follows the session's
latest turn. A date chip written for a moment (a timestamp whose label names a
time, as agents write a busy block) shows that moment's day and time in the
viewer's zone, such as "Today, 3:15 PM"; a day chip shows the day alone.
`@mention` a person in a prompt to tell the agent who you mean: the mention reaches the
agent as a chip, but it notifies nobody and shares the session with nobody. The same holds
in a private conversation with an agent (an agent DM): naming someone there, in your message
or the agent's reply, does not notify them; only the DM's owner still hears a mention of
themselves.

In Home, a new Agents conversation, and an existing agent session, files can be
attached to a prompt three ways: drop them anywhere on the composer (a
"Drop files here to send them to the agent" overlay appears), paste them from the
clipboard, or choose **Add photos** / **Add files** from the **+ (Add)** menu.
Every file uploads to the static file service and shows as a chip above the text (media thumbnails, document
pills with a remove `×`); **Send** is disabled while an upload is pending. The agent
receives each file as an ACP `resource_link` (a URL it can fetch) after the prompt text,
and the sent prompt renders its files in the transcript (image thumbnails and
video previews that open the same lightbox as channel media; file chips that
open the file). A prompt may be files only, including the
first message in a new conversation. Uploading attachments survive switching the
agent or opening repository settings; sending clears the attachment previews.
Open queued prompts
list their attached file names under the text; editing a queued prompt keeps them.

On a local stack, the in-memory agent reads uploaded image attachments from local
storage and sends their bytes to the model. The provider does not need access to
the stack's private hostname. This also applies to images in earlier turns when
resuming a conversation after a service restart.

A long conversation with the in-memory agent stays within its model's context by
itself. Once it fills 60% of the model's window, a summary of all but the latest
turns is written in the background, with each image described, and the agent reads
that summary in place of those turns from then on. The transcript keeps every
message and shows a "Context compacted" line where the summary landed. The agent
does not pause to summarize unless the conversation would otherwise not fit its
model, as after switching to a model with a smaller window, or the message that
crosses 60% is itself long (a tenth of the window or more), as a large paste is:
that message waits for the summary so it has room at once. To recover an exact
detail from the summarized part, the agent runs a **ContentSearch** step scoped to
its own session. A message that alone takes more than half of the model's
window is refused with "This message is too long. Split it into smaller messages
or attach it as a file." `/compact` is an ordinary message to every agent: the
transcript shows it as sent, followed by the agent's reply; a "Context compacted"
line appears only when the agent reports a compaction, at the point in the reply
where the summary landed: a summary that finishes while a tool runs splits the
tool group, with the running call above the line and later steps below it.

Cursor walkthrough files the run re-hosts appear in the transcript after the
answer: screenshots as images, recordings as video players, and `.txt` / `.log`
files as an inline `txt` code block (not a download link). Larger or non-UTF-8
text stays a link.

When a Cursor run subscribes to something outside the conversation (a CI run,
a pull request, a Slack thread, a Linear issue, a timer), Cursor feeds the
event back as a prompt wrapped in `<system_notification …>`. The transcript
renders that as a full-width event card, not a prompt bubble: a source header
(e.g. **GitHub · CI checks**, or **GitHub · Pull request comment ·
coderabbitai** naming the sender), a pass/fail pill when the event carries a
`conclusion` (or a pull request `action` other than created), the body, and
chips for the repository, branch, short commit, pull request (`#N`) and check
count, plus **Open** for the event's or comment's link (repository, commit
chips open GitHub; the pull request chip opens the PR in Macro once synced,
otherwise GitHub). Cursor's escaped XML body is decoded; a
GitHub body (a whole PR comment) renders as markdown, cleaned as the PR block
cleans comments, and other sources' bodies stay plain text. A body more than
60px past 240px starts collapsed to 240px behind **Show more**; opening a
`<details>` inside it opens the card. Attributes the card has no face for appear as `name: value`
chips; the subscription id is hidden. The same tag renders as the same card anywhere internal markdown
is shown; a tag inside a code fence stays code. Text between notification
blocks keeps the message in its author's prompt bubble. Card links accept
only HTTP or HTTPS URLs; invalid repository links stay as plain chips and
invalid event links are omitted.

On mobile the composer (and any queued prompts above it) floats in the bottom
accessory region above the dock — same placement as channel and AI chat — so it
stays tappable and clear of the home indicator. The box is full width; the text
sits on top and a footer row holds only + on the left, with the model
(as a provider logo and name), dictation, and **Send** on the right. On touch devices Enter on the
virtual keyboard inserts a newline and never sends; only **Send** submits, the
same as channel composers. This also applies to the Agents workspace session
and new-conversation inputs and to the mobile **Ask AI** composer. On desktop
Enter still sends and Shift+Enter inserts a newline. Tapping the model opens a
bottom sheet listing every model the same way, with a check on the current one
— pick a row to switch. Models read as names even when the runtime reports
only ids: Macro Agent's `anthropic/claude-sonnet-5-5` shows as **Sonnet 5.5**. On desktop the
transcript and composer use the shared channel message width so expanding **Context** only
grows vertically; your messages are right-aligned bubbles and the model pill
sits inside the composer's bottom row, before the microphone and Send or Stop. Tap the session title
to open the title menu (caret), then **Rename** — that opens the generic entity
rename dialog. Do not expect a tap on the name itself to start
an inline edit.

When the session has opened a pull request, a compact `#N` status chip
appears in the header (top right) and in the side-panel Details. Until
GitHub has synced the PR, clicking it opens the pull request on GitHub; once
synced, the chip previews it on hover (with **Open on GitHub**) and a click
opens the PR view in a new split beside the session (in place on a phone).
The icon and status word follow open / merged / closed. Merging happens from
the PR entity's top bar or from a channel Magic Chip's PR row, not from this
header chip.

Agent prose sets the documents, sessions, pull requests, and contacts it
mentions in the accent color, as people mentions already are.

Tool rows show the tool's own name without an MCP server or workspace prefix.

Individual tools appear as bare rows with no icon or indent, in the group
header's tone: the tool name, then any detail and result summary in a dimmer
tone. A successful call shows no outcome. The caret after them appears on hover
or keyboard focus, and always on touch, and the whole row opens the results; it
points right when collapsed and down when expanded. Macro tools such as
**Search** read the same way: the query in the detail tone, the result count
right after it, and found items listed flush below in the row's tone, without
icons. Code search output and read paths open as plain text, not a boxed block.
Individual results start collapsed. Existing rich result views retain their own content and controls;
when a result view provides its own disclosure, use that control rather than
adding a second nested disclosure. Counts come from structured responses,
edits show additions/deletions, and other tools show their outcome. A Macro
tool call keeps the same label as its successful row in every state,
never the tool's code name: while it runs its text shimmers; a call cut off when
its turn ends reads **Stopped**; a failed call looks like a finished one, with
no **Failed** label, failure color, or fade, and when the tool gave a reason,
the row's caret opens it. A terminal call that exited non-zero shows its exit
code only inside its output. Only a call whose arguments do
not fit the tool (still arriving, or malformed) keeps the summary row with the
tool's name. Labels stay in the present tense (**Fetch**, **Read email**) until
a result arrives.

Only tools with a supported result view can expand. Unknown tools, unsupported
drafts, and payloads that do not fit their renderer stay as summary rows with
no caret. Tool arguments and results never fall back to raw JSON.

Consecutive tool calls, programs and thoughts between two pieces of the agent's
text form one group, with the thoughts before, between and after its calls; a
run of thoughts with no call stays as separate rows. A blank line the agent
emits between calls is not text and does not split the group. Subagents, tools requiring user input, presented views and tools that
render their own answer stay outside groups so they stay visible during other
tool bursts. A group never opens on its own and has no scrolling window: opened,
it lists every call in full, and that stays open as the group settles.

Only one group of a turn is live: the last one, while it closes the message,
or while one of its calls is still out and only a prompt waiting on the person
about it follows. Its row is the turn's one
working indicator, the same activity line a channel reply shows: the working
dots and the step the agent is on (**Reading AgentMessage.tsx**, **Running bun
run check**), taking turns every 2s among steps running at once and otherwise
naming the latest; **Thinking** while the trailing thought streams. No working
row stacks under it, and an earlier group never shows as working. Once the turn
moves on, the group settles to **Used N tools**, with no failure count.

A subagent row is titled by the call's short description, else the first line
of its brief, and says **Running** or **Done** (a failed one says nothing);
expanding it shows
the **Instructions** and the **Result**, its own steps in a bounded scrolling
area inside its card. A long title truncates before the state, never over it,
on phones too.

The group and thought carets sit immediately after their labels and appear on
hover or keyboard focus, and always on touch. Expand an edit row to view its diffs. Result bodies load only when their
row opens; syntax highlighting may appear after the diff text. Opening a session
or expanding a group should leave the app responsive, even when the session
contains many file edits.

Agent sessions present views from code with `execution.views.present(view)`,
a review with nothing saved; there is no direct view tool.
The agent decides when to present one without being asked, usually at the end
of a turn that made, changed or sent something, or to answer a question about
workspace data, and it does not mention again in its reply what the view shows.
The server decodes the view before it is drawn: a view that does not decode
is never presented, and the agent is told what to fix.
The call the harness presents (`view_<id>`) draws the view directly in the
reply and stays visible without opening a tool row. Every agent chain with
`ExecuteCode`, including external coding agents connected through Macro's MCP
server, can present one. AI chat's `DisplayResults` calls render the same
way, from the view the call returns; nothing draws while the call streams.

A presented view breaks tool groups before and after itself; later calls start
a separate group. Its dashboard supports markdown, timelines, entity lists,
channel messages, item cards, calendar agendas, tags, charts and bot token cards
(minted in the viewer's browser, so the secret never reaches the agent), using
the same full-width view as AI chat. An item card (one to four items: a document or
spreadsheet, an email thread, an event, a project, a channel, a routine, a form
or an initiative) loads its item with the viewer's own access and opens it; a
routine's card can pause it or run it now. An agenda loads its events live
from the viewer's calendars and groups them by day. A tags widget nests tags
to any depth as coloured pills. A chart draws numbers the agent worked out (one
to 300 labels, one to five series) as bars or a line, the way a saved query's
chart draws, with a legend for several series and a tip on hover; labels that
are all calendar days (`2026-11-20`) read as dates, in calendar order whatever
order they came in. A chart whose series do not
each give one value per distinct label is never presented, and the agent is
told what to change. Data in a Macro database is charted with a saved query
instead, which stays live. A list holds a fixed height and says how many
items are below it. The dynamic UI gallery (`/app/component/dynamic-ui`) shows
each widget. Task list titles wrap above their live properties and timestamps;
side-by-side project groups stack below 672px of available container width,
including a narrow split on a wide screen. Check full long and unbroken titles
at phone width and in a narrow split, then open a task from its title.
A finished call
with no view shows **Couldn't render dashboard**; a failed call shows only its
plain row, without a disclosure.

The development gallery at `/app/component/agent-ui` includes **Replay tool
calls** and **Replay fast batch**, both using the message renderer. Check that
the group stays one live line naming the running step, never opens on its own,
and settles to **Used N tools**. Its carets should still expand the results,
and reduced motion disables animation.
Check that rich result controls still work and a presented view stays visible
between surrounding groups. In **AgentMessage (end-to-end)**, expand the group
and confirm unknown tools have no individual disclosure or JSON payload. Repeat
at a narrow viewport width. `/app/debug/agent-progress` renders the same replies
in a DM, as a channel mention, and in the session, one tab each; **Expand all**
opens every group and tool result at once.

While a turn runs tool calls, the server words them as one live status line
("Searching your workspace…", "Reading your emails…") with a cheap model and
pushes it to every viewer (`agent_session_activity`). It replaces the steps on
the live line of the group the turn is in. The line carries no count (the
server drops a trailing "(N)" the model adds), and nothing stands beside it;
the caret still opens the calls, and a settled group reads **Used N tools**.
It also replaces the
open activity line of an agent reply in a channel, and shows under a working
session's row in the Agents list. It is
throttled per turn (every 4s for the first 10 lines, then every 15s, at most
120), never stored, and cleared when the turn ends; a surface opened mid-turn
shows its usual label until the next line arrives. Sessions owned by no person
get no line, and the PostHog flag `disable-agent-activity-summary` turns lines
off for an owner.

A thought row reads **Thinking** and shimmers only while it is the last part
of the turn the session is working on. Earlier thoughts settle to **Thought**
as soon as a tool or answer follows, including during long Cursor turns. A
thought after a tool call belongs to that call's group, at the end of a message
too: the group's live line says **Thinking** while it streams. A run of
thoughts with no call in it stays as separate rows.
Only the newest turn can be live: once the composer stops showing the
agent as working, every Thinking label, live group line, shimmering
tool title, and working row settles — earlier turns never shimmer, even ones
the runtime cut off mid-call. Shimmer identifies current activity: an active
tool and its containing group can shimmer together; completed rows stay still.
Working and Thinking use the same text shimmer and keep its phase when the
status changes; both lead with the working dots, a small plus of five dots
that turns to an × and back in 45° steps while its dots brighten one at a time
in a scattered order, so the label stays put when Working becomes Thinking. Check both
labels in light and dark themes at desktop and phone widths: each pass should
lift the whole label quickly from dim, fade it back, and rest dim before the
next, with no highlight returning at the opposite edge. With reduced motion,
labels and dots stay still.

### Sharing a session

In the Agents workspace, saved sessions use the shared top-bar controls: session
icon, title and action menu, Share, Copy Share Link, and a side-panel toggle.
There is no breadcrumb because Agents has no subspaces. Unknown model providers
fall back to the chat icon. The toggle (or `]`) opens the session's Details, Plan,
Changes, Activity, and References sections when available, beside the transcript in wide
layouts or over it in narrow layouts; it does not open another split.
Details lists Status, Agent, Model, and dates for every session; the Runtime
row appears only for coding runtimes, never for in-memory chat agents.
`References` is the same section documents show: one row per channel message that
`@`-mentioned or shared the session (sender, channel chip, time, and a two-line
message excerpt), per comment on a document, project, CRM record, or call that
mentions it (sender, parent chip, time, excerpt), and per document that mentions
it (author and document chip). Click a row to open that message, comment, or
document in a split; a comment row opens its parent at the comment. The section
is hidden until at least one reference exists, lists channels you belong to, and
lists comments only on parents you can view.
New conversation pages have no disabled session action buttons. Older chats
also have one header row, and empty chats show a simple conversation prompt
instead of the standalone recent-sessions and tips surface.

Saved sessions have **Share** and **Copy Share Link** in the desktop header;
on mobile, open the session title menu and choose **Share**. The owner can
select people or channels, choose their access level, and send the session with
an optional message using the same Share dialog and mobile drawer as tasks.
Like other Share composers, it supports pasted images without a paperclip button.
Sessions also support **Share** from entity list menus and the entity sharing
shortcut; with several list rows selected, list **Share** opens the bulk dialog
in [Entity action dialogs](navigation.md#entity-action-dialogs) instead.
**People with access** lists the owner and shared conversations;
the owner can change or remove a conversation's access. On desktop, hover or
focus a group conversation's shortened name to see its participants in a compact,
wrapping tooltip with commas between names. When that list holds
nobody but the owner — what a participant who cannot read the other grants
sees — the section is titled **Owner** instead. **Link sharing** offers
None / Public / Team and an access level. **Team access** shares directly with
the owner's team when one exists. On mobile these controls are in the Share,
People, and Link tabs, and the People tab is likewise named Owner when only the
owner is listed. View and Comment allow reading; Edit also allows
controlling the session. View-only sessions keep the composer, model selector,
and queued-message controls disabled. **Copy Share Link** remains in the header. Cancel
closes the composer without sending.

Sharing a session reference in a message grants View by default and preserves
an existing grant. Use the access selector to grant Comment or Edit.

Other participants can copy a link for people who already have access, but
cannot grant access or change sharing settings. Copying a link alone never changes permissions. New,
unsaved session drafts do not offer sharing.

Agent sessions in the `@` menu use the shared Quick Access feed, loaded when the app opens. Search matches session titles and agent names. The initial feed covers the 500 most recently updated accessible sessions; it does not load transcripts.

### Replying to selected agent text

On desktop, drag to select transcript prose or expanded **Thought** text, then
choose **Reply to this** above the selection. The composer inserts a single-line
**Replying to** preview with the same quote-reply styling as channel replies.
Click the preview to open the full **Referenced text** viewer. While editable,
hover the preview for its menu: **Copy**, **Convert to text**, or **Delete**.
A plain-text paste over 1500 characters outside a code block collapses into a
**pasted** chip that opens the same viewer, titled **Pasted text**. Text in
either viewer can be drag-selected and copied, from the composer and from sent
messages.
Selecting text in the composer or outside the transcript must not show the reply
button; clearing the transcript selection dismisses it.

### Expanded session mentions

Hover an accessible inline `@` session mention in an editable document or
composer and choose **Convert to Card View**. The card is the same Magic Chip used
for agent responses and follows the session's latest turn as it streams. Use
**Collapse to mention** in its header to restore the compact underlined title.
The display choice survives reload and copying; expansion still references the
same session and does not invoke a bot. Compact mentions do not load transcripts.
Existing announcement chips remain locked to the turn they announced.

### Reviewing a linked GitHub pull request

Sessions with a linked GitHub pull request capture that PR's diff when each
turn ends, regardless of the coding runtime. Unpushed workspace changes and
branches without a PR are not included. The capture is the same stored diff the
PR's Changes pane in Reviews shows for that base and head. On the PR detail,
the `+N −M` diff count pill also opens Changes when available; otherwise it stays
a passive count. The session header gains a **Changes** toggle with green
additions and red deletions (`+N −M`); it opens a resizable **Changes** pane
beside the transcript (drag the 1px divider between them). Clicking it again closes the pane.
In the Agents workspace, changes reach the top of the main area. The session
title, share, and sidebar controls stay above the conversation on the left;
the **Changes** toggle stays visible, ghost while closed and active while open.
Chat sessions on Macro's in-memory harness have no repository, so they show
none of this: no **Changes** toggle, pane, hand-off card, or review-notes chip,
and the title menu offers **Open repository** only when the session has one.
The session's split stores the pane in its own search params:
`s<N>.changes.pane` (`split`, or `full` when spotlit) and `s<N>.changes.style=split`
for side-by-side diffs, where `<N>` is the split's index; defaults are left out.
Copying the URL preserves that view, and reload restores it. Opening and closing
the pane are Back/Forward steps; switching the diff layout is not. A plain
session URL starts with Changes closed, and leaving the session or closing its
split drops the state.
Divider widths, whether the file tree shows, collapsed files, and review notes
stay local to the PR or session.
The pane (`[role="region"][aria-label="Changes"]`) slides in from the right edge
on open and slides fully off that edge on close, without fading in either direction.
In split view, the conversation shrinks alongside entry and expands alongside exit,
without changing width eagerly before the slide or snapping after it finishes.
The pane has no outer top, right, or bottom border; the resize divider remains.
Reduced-motion preferences disable both animations. Closing retains the pane until
exit finishes; reopening during exit keeps the same pane mounted. From full width,
the conversation appears behind the sliding pane instead of leaving blank space.
The shell opens before patch parsing and diff rendering; off-screen
diff bodies load as you scroll or select their files. A selected file's header
stays aligned when earlier diffs finish rendering. Wheel, pointer, or keyboard
interaction releases the anchor for manual scrolling; refreshing files does not
jump back to an unchanged selection. Its header row
(`[role="group"][aria-label="Changes controls"]`) has no visible Changes title.
It shows `head → base · #N` as one plain-text button (**View pull request #N**) that
opens the PR in Macro once synced, as other Macro items open (otherwise GitHub; hosts
that open PRs only on GitHub show a GitHub link instead),
with an underline on hover and no icon or pill background. The header Changes toggle
has no diff totals and becomes icon-only below 28rem of header width, retaining
its accessible name, tooltip, and pressed state. When open, accent text and a tinted
background match the side-panel emphasis. Beside the branch link and PR number,
exact `+N −M` totals and five green/red squares summarize the addition/deletion mix
in both split and full-width layouts. At full width, a smaller PR title appears
before the branch link. If the header lacks room, the smaller
branch/PR/count metadata wraps below the title; pane actions remain separate.
Missing titles and totals stay hidden instead of showing placeholders or captured
estimates. Hovering a file header highlights its row.
Narrow panes truncate the branch range but keep the PR number visible. Wide hosts offer
**Expand changes to the full width** (pressed while spotlit; its label becomes
**Back to the split**) and **Close the changes pane** on the right. At 720px or narrower,
Changes opens full-width automatically and hides the width toggle, preserving the
saved wide split ratio and draft. Widening restores the requested wide layout.
With files loaded, the file tree
fills the body height; its fixed header (`[role="group"][aria-label="File tree controls"]`)
shows the file count on the left and **Hide file tree** on the right.
The tree rows scroll below that header. Borderless controls float above the diff
stack (`[role="group"][aria-label="Diff controls"]`): **Unified / Split**
(`aria-label="Diff layout"`) on the left, and **Collapse all / Expand all** and
**Refresh pull request changes** on the right.
There is no second toolbar spanning the pane. On non-touch devices, Unified/Split
retains its text labels even in a narrow diff column. Hiding the tree moves the file
count and **Show file tree** into the diff controls, while **Collapse all / Expand all**
stays above the diffs. At 720px or narrower, and on touch devices, the tree starts
closed and **Show file tree** opens an animated drawer over the diffs without
resizing them. File selection, Escape, the backdrop, or **Hide file tree** dismisses
the drawer and restores focus to its opener. Drawer visibility never changes the
saved wide-tree preference or width. Phones keep unified diffs and omit layout
controls, with **Back to conversation** closing Changes.
Closing the drawer releases its dialog handlers immediately; the exiting tree
frame stays inert, so the animation does not intercept Escape or steal focus.
Returning from full width restores the previous split ratio without replaying
the opening slide or losing the conversation draft, diff state, or scroll position.
Drag the divider beside the file tree to resize it, or focus that divider and use
Left/Right (Shift moves farther). Its width persists locally. Hiding or showing the
tree animates its width with the same reusable transition as sidebar sections,
while the diff column and divider move alongside it. The divider remains visible
but inert until exit completes. Reduced-motion preferences skip the motion.
Starting a divider drag or keyboard resize, or changing the outer split or viewport
width, settles the animation synchronously so solved geometry applies immediately.
Hiding retains directory expansion and does not reload the diff stack.
The body is a file tree (`[role="group"][aria-label="Changed files"]`, rows
styled like Drive's folder tree, directories compressed along single-child
chains with **Collapse / Expand** buttons, each file's +/− counts and status
letter A/M/D/R; the arrow keys move between rows and Left/Right close and open a
directory) next to a scrollable stack of file cards. Expanded cards keep their full height;
**Collapse all / Expand all** hides or restores their bodies. Each card's header has a disclosure
caret, the path, `+adds −dels`, and **Copy path**. A successful copy briefly shows a
non-pulsing checkmark and announces **Path copied** without collapsing the file. Repeated
copies show feedback for the latest click, not an older result. Diffs render
with Pierre; hover a line and click the accent **+** in the gutter (drag for a range) to leave a
review note for the agent (`aria-label="Review note"`; `Cmd/Ctrl+Enter` adds,
`Escape` cancels). Notes hang under their line as "queued for the agent" and a
**N review notes queued · Send to agent** chip appears above the composer.
The chip's count row expands (`aria-expanded`) to show each queued note's
file, line, and text so the reviewer can read or edit them before sending;
**Send to agent** then posts one prompt listing every non-empty note by file
and line and marks them "sent to agent". Sending a typed composer message
while notes are queued includes those notes in the same prompt and marks them
sent — a second Enter does not post them again. Clicking a note's path opens
that file in the Changes pane. Notes never go to GitHub. Collapsed files and
unsent notes persist per session in localStorage. A fresh capture expands files
with at most 40 changed lines (additions + deletions) and collapses larger files,
on desktop and phones. File toggles and **Collapse all / Expand all** override
these defaults; selecting a file in the tree expands it.

An agent's references to changed files in its reply are links: markdown links
(`[pane.tsx:12](apps/web/src/pane.tsx#L12)`) and inline code that names a changed
file (`apps/web/src/pane.tsx:12-14`, an absolute checkout path, or a path from a
subdirectory that only one changed file ends in). Clicking one opens the Changes
pane, expands and scrolls to the file, lights the referenced lines on the head side
(old side for a deleted file), and scrolls the first referenced line into view; a
line outside the diff's hunks lights nothing and leaves the file header in view.
`file://` links and bare names with a line (`package.json:5`) work too. A relative
link to an unchanged file opens it on GitHub at the capture's head commit; an
absolute one, or one climbing out with `..`, shows a toast. Bare identifiers in code (`pane`) never link, and
sessions without changes keep links as before.

The Changes pane header and sidebar totals display the linked PR's `additions`
and `deletions` returned by the GitHub API, without summing transcript edits.
The header toggle itself has no totals. The sidebar lists files from the captured PR diff.
Counts refresh when a capture changes and every 30 seconds while the session is open.
Zero-valued counts and unavailable GitHub statistics are hidden; a missing PR
or failed GitHub request never falls back to estimated transcript totals.

While the pane is closed and a capture has files, a **Changes ready to
review** card sits above the composer with **Review changes**, **Pull request
#N** (opens the PR in Macro once synced, otherwise GitHub), and **Dismiss**. With no linked PR, the pane explains
that a GitHub PR is required. Ask the agent to open one and register its URL
with `set_pull_request`, then use **Refresh changes**. An unavailable or
oversized PR is explained in the pane; there is no branch or container fallback.
Refresh request failures show a retry banner while keeping the last diff visible.
The pane does not create PRs or generate their descriptions.

### Failed session rows

A failed agent turn shows a red five-dot × in the redesigned desktop Agents
list, including after reloading. Home and the legacy phone list keep their red
status dot. Open the row to read the existing transcript error. Starting another
turn clears the failure indicator; unread state remains independent.

### Live development previews

Coding agents can call the internal **SharePreview** tool with their local HTTP
server port and execute the returned SSH script in that same environment. Keep
the server running while editing; ordinary HTTP and WebSocket HMR traffic are
forwarded. Never paste the script or its credentials into a final chat message.

In an agent session (`/app/coders/<uuid>` for a coding session), the banner
above the transcript moves from **Agent is
connecting a preview…** to **Agent is sharing a preview** once HTTP is reachable.
Click **View preview ↗** to open a new tab. Any viewer of the agent-session entity
can open it; a copied preview URL alone does not authenticate another browser.
Allow popups if opening is blocked. The destination is an isolated HTTPS origin
with normal root paths and no authorization query parameters.

The owner can click **Stop sharing** in the banner; open preview connections
close. Disconnection and expiry leave a banner asking the agent to share again.
Leases last up to one hour and expire after 15 minutes without browser requests.
Continue prompting in the agent session while the preview tab stays open; page
edits should arrive through the app's own HMR connection. Control requests, SSH,
and preview navigation can reach different replicas without requiring sticky
sessions. A rolling restart of the tunnel owner may disconnect its previews;
the banner becomes offline within 45 seconds. Ask the agent to share again.

### Transcript navigation

Agent sessions reuse the channel's TanStack `ThreadList`. Opening a session lands
at the latest message, including when history arrives after the empty view. Short
transcripts start with 16px of top padding, with the user prompt followed by the
agent response; streaming output grows downward into the available space. Only
the visible rows and an overscan buffer are mounted: scroll to older turns before
searching their DOM text. On iPhone and Safari the buffer above extends twelve
viewports, so a long fling up a transcript of tall replies keeps its momentum
instead of stopping at a false top.

Search links add `agent_message_turn=<zero-based turn>&agent_message_author=user|agent`.
They wait for history to load, then scroll to and highlight the matching folded
message instead of staying at latest. Clicking another hit (including in an already
open session) repeats the jump. Manual navigation or **Scroll to bottom** clears the
message highlight; incoming output does not repeat the search jump.

- New messages and growing streamed replies follow while within 50px of the end.
  Scroll up to read history without being pulled back by subsequent output.
- Far above the end, scroll downward to reveal **Scroll to bottom**. Clicking it
  returns to latest and resumes following. On touch devices the round **Jump to
  latest** button above the composer replaces it and shows whenever the transcript
  is away from the end. The right-edge custom scrollbar is also
  drag-seekable, like channels.
- Select mounted transcript text to use **Reply to selection**. Streaming updates
  retain message-row identity; scrolling a row outside the virtual window can
  unmount it, so finish selecting/quoting before navigating far away.
- On mobile, messages scroll behind the floating header and composer. Their insets
  are included in list measurements. Keyboard show/hide and composer/queue height
  changes keep latest visible only if the reader was already pinned.

Regression check: open a long session, let a reply stream while at latest, then
scroll several screens up and confirm output does not pull you down. Scroll down
to reveal the overlay and return to latest. Repeat with a short session and on a
physical phone while opening/dismissing the keyboard, both at latest and in history.

After a harness server crashes and its lease expires, the session stops showing
Working and becomes disconnected without requiring a new message. Its transcript
is preserved; recovery does not replay the prompt or retry tool calls. Open chats
refresh the durable history while preserving live events arriving during the read,
so a session that has already resumed stays active. Verify that a transient history
read failure retries automatically while live messages continue, and that closing
the chat cancels pending retries.

A turn starting or ending does not refetch the log: its update carries
`logLive`, and its frames arrive over the live follow. Only an update without it
(crash recovery) rereads the durable log. While a reply streams, the cached log
is written once the follow has been quiet for five seconds, the fold reports each
changed message once per run, and the reply's markdown re-renders only its last
section (`StaticMarkdown`'s `sections`). To check, open a long session beside a
channel, start a long reply, and type in the channel two minutes in: keystrokes
should not stall each time a run lands (about every 1.5 s).

When a session reconnects using ACP load, the last committed conversation stays
visible while history is reconstructed. A successful load replaces the transcript
once, including prompts, thoughts, and tool results; it does not append another
copy. Replayed rows can change content type under existing message or tool IDs;
the live transcript must show the new content without an error or a reload.
A failed or interrupted load leaves the previous conversation visible, and
late replay notifications remain hidden across initialization/reconnect markers
until a valid session open or dispatched prompt establishes live traffic. Reopening
the session shows the same committed history. Initialization, creating a session, and ACP resume do
not by themselves clear existing messages. Channel agent-reference previews follow
the same replacement behavior. Every successful load can replace history with an
empty transcript, including historical lookup-only Cursor load acknowledgments.
If a load finishes while the browser
is fetching history, buffered content from before the selected history boundary
must stay hidden; subsequent live messages must still appear.

### Sending and queueing

- Sending is never blocked by a running turn. A prompt sent mid-turn is queued
  **server-side** and dispatches automatically when the current turn ends, one per turn.
  The queue holds at most 50 entries; past that a send is refused with an error rather
  than queued. Waiting prompts are written through to the session store as they are
  accepted, edited, or removed, and are restored when the session resumes after a
  harness restart — they must not disappear if the managing replica drains.
- Queued prompts render as a list between the transcript and the input, newest at the
  top — the prompt about to be sent sits at the bottom, immediately above the input.
  The list is capped at the smaller of 40% of the viewport height and 24rem. Past that
  it scrolls on its own and starts scrolled to the bottom, so the next-to-send row stays
  visible. Scroll up inside the list to reach newer entries; no extra count row hides
  messages. Each prompt starts as a single-line preview, including long messages.
  The preview is rendered markdown: links and `@` mention chips appear as they do
  in the transcript, never as their `<m-link>` / `<m-document-mention>` markup, and
  clicking one opens the row rather than the link. The open editor has the
  composer's `@` mentions, links, emoji, and code.
  Click a preview (or press Enter/Space on it) to edit the message in place: the
  editor takes the preview's spot in the row, so the text appears exactly once,
  with the row's `Queued` label, `Steer`, and remove controls still beside it.
  Opening another row closes the previous one. The editor scrolls within the
  smaller of 32% of the viewport and 16rem. Enter saves the edit and closes the
  row (Shift+Enter is a newline); Escape throws the typing away, shows the saved
  text again, and closes the row; both return focus to the composer. Focus moving
  to another control outside the row (the composer, another row) saves and
  closes it too, while the editor's own link menu keeps it open; on a touch
  keyboard Enter is a newline and tapping the composer is how a tapped row
  closes. Escape with a mention
  or emoji menu or the link popup open closes that menu only. Opening and closing an untouched row
  never sends an edit, and emptying a row brings its saved text back rather than
  saving nothing. Each row shows a `Queued` label (with `by {user}` when someone else
  queued it — several users can stack prompts in one session's queue), an
  always-visible remove (`X`) button, and, while a turn is in flight, a `Steer`
  button. Steering moves that message to the front of the queue and cancels the
  current turn, so it runs next, ahead of anything queued before it. Editing and
  removal are possible only until the entry dispatches; after that the row simply
  becomes the next user message in the transcript.
- Keyboard: Up at the very start of the composer input opens the bottom
  (next-to-send) queue row for editing; further Up presses walk toward newer entries,
  Down walks back and past the bottom row returns to the input. With an empty
  composer the busy action is Stop, and a plain Enter steers the top (newest)
  row, once per press;
  otherwise the queue drains in order, oldest first,
  as each turn ends. Steer on a queued row is the interrupt for that one message. Each
  Steer shows its message as a pending bubble at once and drops its row; consecutive
  ones never wait on each other in the UI. Their steer requests go out one at a time in press order, each after the
  previous message leaves the server queue, so three rapid presses send three messages,
  each once, in that order. A refused steer brings its row back labelled `Not sent`; it
  stays queued and can be steered again. Typed composer text still takes priority and Enter
  queues that new prompt normally.
- The stop button cancels only the **current** turn. The queue keeps draining: the next
  queued prompt starts a new turn. To fully quiesce a session, remove the queued
  entries, then stop.
- **Permission prompts.** Everyone with **Edit** access to a session may approve or
  reject its ACP permission requests, even when they did not create the session.
  A pending request shows one `Approval needed` card above the composer, with
  the command or affected file separate from the actions. The transcript does
  not repeat the pending request.
  `Allow once`, `Always allow`, and `Deny` answer immediately; `Always allow`
  shows the agent's rule text as its tooltip. `More options` holds any further
  remembered choices with their full rule text. Native Herdr sessions (Claude
  Code or Codex in herdr) offer `Always allow` for recognized approval
  dialogs; see `crates/ai/macrod/README.md`. Channel Magic Chips expose the same
  approval card in place of their loading state, alongside existing questions.
  Only authenticated users with **Edit** or **Owner** session access may answer;
  bot, harness, and internal-service credentials cannot approve on their behalf.
  Viewers and commenters see a waiting notice without
  action buttons. Stopping a turn cancels open requests; answered requests show
  a compact outcome such as `Allowed once` or `Denied` in the transcript.
  Permission requests and questions both put the agent in a waiting state.
  Several permissions may be pending alongside one question; answering one leaves
  the others available. Controls disappear when their turn ends, is stopped, or
  disconnects, and old transcript requests cannot answer a later turn's request.
- **Machine bypass setting.** Bypass is a setting on the machine, decided only
  on the web. Settings → Agents → Machines → New machine offers
  `Allow bypassing permission requests`, off by default; enabling it warns that
  agents may run commands and edit files on the machine without approval. Each
  paired machine then has it as `Don't ask before acting` in its `Options` menu
  (a sheet on touch; enabling asks for confirmation, and only the owner can
  change it) and a `Rename` action; a change reaches live sessions from their next turn, with
  no re-pairing. macrod has no Full Access or scope setting; its Config tab shows
  these values read-only and links to Machines.
- **Agent permission policy.** Settings → Agents → Runtime shows `Always prompt`
  and `Always bypass` only for local macrod harnesses. The larger `Always bypass`
  choice is labeled `Suggested`; the label does not select it. Macrod defaults to
  prompts; bypass requires both the machine's setting and the agent's explicit
  choice; otherwise the form says to allow bypass in the machine's settings.
  Built-in Macro, in-memory, Cursor, and Codex runtimes always bypass and have no
  permission policy selector. The backend enforces these policies.

Locally sent user messages in both AI implementations enter with a short upward
slide and fade. On touch devices, messages lift into place with a gentle settle;
the text reaches full opacity early and keeps its final size. History and
remounted messages stay still; reduced-motion preferences disable the transition.

Every model control — production chat, the agent composer, running sessions,
and the default-model fields in Settings — is the same `ModelCatalogPicker`: a
searchable popover on desktop and a searchable `Choose a model` bottom sheet on
touch devices, both with **Suggested** first and the complete provider catalog
behind **More models**. Its Suggested lists the newest release of each model
line in the catalog; a default saved in Settings is that concrete release.
Tapping or choosing a model applies it and closes the menu. Locked models stay listed, dimmed with a lock, and open the upgrade flow.

On phones, the chat model control appears as a provider icon while the software
keyboard is open. Its accessible name is `Choose model, <model name>`.

Chat title icons follow the selected model's provider, including the agent
system's live model. Soup rows use the model included in the list data, with a
saved local draft selection taking precedence. Icons do not query chat transcripts.
Rows without model data show the standard chat icon. Claude models use the Claude sunburst logo; OpenAI and Google use their
provider logos; unknown providers in chat titles reserve the icon space.

For a Macro agent session, changing the model must settle on the selected model
and update the title's provider logo. Check this with an OpenAI override when
starting a session and when changing an existing session before its first prompt.
Reopening or resuming the session must retain that selection and logo.

Both AI composers display their model trigger label at the input text size
(15px), using the softer secondary text color. This includes the agent model
catalog trigger and mobile model sheet trigger. Opening the agent model
catalog focuses the `Search models` field so you can type immediately.
The search field is borderless inside the menu. New-session and active-session
model triggers use a transparent round pill with a background only on hover,
15px icons, and compact spacing,
matching the production chat composer's proportions.

Soup and recent-chat icons recognize the provider in the saved model ID even
when that model is no longer selectable. For example, `openai/gpt-4o` retains
the OpenAI logo; an unknown provider shows the standard chat icon instead of
defaulting to Claude. A recognized per-chat selection takes precedence over the
server model. New sends record that selection before navigation or a background
send, so list icons can update immediately. Restoring a draft without a valid
model lets the composer use the chat's saved model before applying its default.

Agent header PR chips resolve their GitHub URL once and receive saved PR metadata
through connection gateway. A newly opened PR can remain unresolved until its
webhook sync completes; its chip should then appear without a page refresh.
Verify status changes (open/merged/closed) while the chip stays mounted, and
verify that reconnecting the gateway catches up changes missed while disconnected.
There is no periodic PR lookup polling.

### Agent reasoning effort

The shared card-first selector controls models, agents, Thinking, and speed.
Its trigger shows the selected name, available Thinking level, and nonstandard
speed glyph. Desktop model picking returns to the card; phone model picking
closes the sheet. Back returns to the card without changing selection.
Thinking and Speed changes leave the card open. The slider commits on release
or each navigation key. Models without adjustable thinking keep the no-thinking
slot; agent cards retain their Model row and show other settings only when supported. Auto opens the model list directly and offers no Thinking or Speed. Back still reaches its card, preserving any custom-agent keep-model control. Search covers all models and agents.
Recent stores five model IDs per user; More models opens the complete provider
catalog. See all retains the existing agent availability and connection groups.
Model names use the host's label, and agent-group headings follow the interface language. Refreshing a provider catalog preserves the focused model row. Returning from the phone sheet restores focus to the card's model button.

A new in-memory model pick resets Speed to Standard after confirmation unless a newer speed choice supersedes it; external-runtime model picks leave that preference unchanged. A draft's explicit model override belongs only to the account and agent that selected it. Recent model choices remain available in memory if storage cannot accept a write.

In an open session, choosing a different model's effort confirms the model first,
then validates and applies effort. Wait for the selector to become available
again. If the model succeeds but effort is rejected, the new model remains
selected with its confirmed effort; the error is shown and no unsupported
setting is presented as accepted.

New conversations confirm selected model and effort settings before sending the
first message. If startup reports a rejected setting or timeout, the first prompt
has not been sent. See [effort capabilities](../architecture/agent-effort.md) for the harness
contracts and test coverage.

Routine model/agent pickers retain model-only selection: they do not offer effort
choices, because routine targets do not save an effort setting.

## Reading skills

Agents in Macro and connected MCP harnesses can discover saved skill documents
and built-in skills with `ListSkills`, then load the full instructions with
`ReadSkill` using the returned `documentId`. `ListSkills` returns the 100 most
recently updated visible skill documents plus built-ins; `SearchSkills` finds a
skill by name, including older skills outside that list. A skill mention's id can
also be passed directly to `ReadSkill`. Code-mode agents get the same through the
SDK instead: `macro.documents.skills({ query })` lists or searches skills,
built-ins included (cognition `GET /skills`), and each result's
`skill.content()` reads its instructions (`GET /skills/{id}` for built-ins).

## Configuring agents from a conversation

The built-in **Configure Agent** skill walks an agent through changing another
agent's instructions or settings on the user's behalf. `ListAgents` returns every
agent the user can manage with its current instructions, runtime, model, channel
scope, connected apps, permission choice, and coding/chat mode; `ConfigureAgent`
patches only the fields it is given. Code mode hides both; the skill there
uses `macro.agents.list()` and `Agent.update()` in `ExecuteCode`. A selected MCP app slug must be a real
Pipedream app; an invented slug is rejected and the agent is left unchanged.
Instructions are replaced whole, so the skill
has the agent edit the current text and send the complete result. Changes reach
sessions opened afterwards; running sessions keep the instructions they started
with. Both tools render as expandable rows in chat, agent sessions, and channel
replies; the profile fields (name, handle, description, picture) stay with
`ConfigureBot`.

The chat's **Read skill** tool row expands to show the full instructions. When
verifying this flow, invoke a saved skill by name, confirm the agent reads it,
and expand the row to inspect the returned content. Document access permissions
apply; ordinary documents and deleted skills cannot be read as skills.

### Agent warm-up

Home's agent composer and the Agents page issue a best-effort authenticated
`POST /agent-sessions/warm`. It starts an unprompted in-memory session, hidden
from history and lists. Opening either page must not add an empty conversation
or execute a model/tool call. A warm response waits until ACP initialization
and the shared MCP listing have finished. On first send, the default agent can claim the
prepared session only when the user, model, and instructions match. Other
personas and changed settings use normal creation. Warm failures must not block
sending. Unclaimed sessions expire after ten minutes; a claimed conversation
must remain visible and usable after that deadline.

Taking a reservation clears it immediately, but replacement preparation waits
until session creation succeeds. This lets a warm claim release its server
reservation before requesting another. An active Home or Agents surface then
prepares one replacement; otherwise preparation waits for the next mount. Verify
a second conversation can reuse that replacement without waiting five minutes,
including when another tab already holds the owner's other warm reservation.
Successful cold creation also replenishes an empty cache left by an expired or
failed reservation. A failed create does not trigger more warming.
An already-started preparation stays in the shared cache across Home-to-Agents
navigation, so mounting the next surface joins that request instead of warming
another server session.
Empty or failed warm responses do not trigger a refill loop, and mismatched
agent settings leave a usable reservation available for the default agent.


### Free-plan models in the new Macro agent

The in-memory Macro runtime uses the session owner's current permissions.
Free users see only Gemini 4 Hydrogen in model discovery and the live session
picker. New and resumed sessions replace an inaccessible saved model with Gemini.
A direct request to select a paid model is rejected, and each prompt rechecks
permissions before inference, including after a plan downgrade. Permission
lookup failures prevent inference. Paid users retain the full supported catalog.
Cursor and paired external runtimes keep their own model rules.

The Gemini 4 catalog adds **Gemini 4 Neon** and **Gemini 4 Carbon** under
Google for paid Macro users. Carbon becomes eligible on December 1, 2026 UTC.
Both are release channels, so the model selector suggests them beside
Hydrogen and a channel pick follows the line's newest release. Any
conversation can switch to Neon or Carbon, including one another model
replied in or one that was compacted. Subagents on the Neon tiers (Neon Low,
Med and High) run Neon at that reasoning effort. If a saved Neon or Carbon
selection becomes unavailable, choose another model before sending.

The catalog is on wherever the `agent-harness-service` Doppler config sets
`GOOGLE_GEMINI_FRONTIER_API_KEY`, and always off locally. The service reads it
only at startup, so restart it after changing it. When Neon or Carbon is
missing from the picker, check that key in that environment, that the owner is
on a paid plan, and that the agent doesn't run on its own provider key. A turn
that fails with "Gemini 4 requires provider request tracing to be disabled"
ran where rig's trace-level request dump would be recorded (`RUST_LOG` enabling
`rig` at trace); `agent-harness-service` keeps rig's debug and trace out of
every sink.

To verify, start a Macro conversation as a free user with a previously saved
paid-model preference: the composer should show Gemini and send that model.
In a live session, confirm the model options contain only Gemini. Backend tests
also exercise direct ACP model-change requests, downgrade, and resume.

## Composing routines from a conversation

The built-in **Compose Routines** skill is how an agent writes or changes a
routine from a conversation. A code-mode session reads it right after the
routines guide, without looking for it, and usually does the whole job in one
program: it finds every item the request names by its exact name with the
SDK (`macro.channels.search`, a name search of `macro.search.page`,
`macro.users.search`, or the list for its kind), asking, with `AskUser` where
it can or else in its reply, when a name has no exact match or several; then
`macro.routines.check` and `create` or `update`; then a one- or two-sentence
reply with the routine's link. The routine is saved switched on. A code step
takes each item from an entity knob holding the item, and never messages the
routine's owner: an Ask AI step tells them, as in the routine drafter. The
exception is a ping or reminder about an item ("ping me on the Q3 plan at 9am
tomorrow"): a once routine whose code step calls `macro.notifications.send`
with the item as its link, so the owner gets a notification on that item. A
ping wanted now is sent at once, with no routine. Hosts without code get the
skill in the form they can follow: each kind's lookup tool (`NameSearch`, `ListLabels`, `ListTeamMembers` and the
like), then `CreateRoutine`, `ReadRoutine` and `UpdateRoutine`.
GitHub triggers are set on the routine's page, not through these tools.
**Compose with agent** (right of **Enabled** and **Owned by** under a routine's
title) opens a
new conversation in a split with the skill and the routine already mentioned,
the caret after them, waiting for what to change.

## Booking links

Ask the AI to find or reuse an existing booking link before creating another.
`ListBookingLinks` returns personal links, current team IDs, full settings and
shareable URLs (including paused links). It also supplies the revision used to
protect edits from concurrent settings changes, and the connected accounts a
personal link can book on: a draft's `emailLinkId` puts its bookings on that
account's calendar, with invitations from its address. Saving refuses a newly
chosen account you can't book on, and Google Meet newly asked of an account that
can't add a video meeting; an unchanged choice whose account was removed since
still saves, and that link takes no bookings until another account is chosen.

Booking links are confirmed in conversation, with no special booking form. The AI
first explains the proposed meeting details, ownership and named hosts, the
calendar account when it is not the primary one, time zone,
availability and date exceptions, booking rules, guest questions and whether the
link accepts bookings. It asks whether to proceed and waits for your reply before
calling `CreateBookingLink` or `EditBookingLink`. An initial request to create a
link is not approval of the proposal. IDs and revisions are discovered through
tools; you should never be asked to enter a team ID, host ID or JSON.

A successful result returns the saved URL, which the AI shares as a booking-link
mention chip (`<m-booking-link-mention>`) rather than a bare URL. Pasting that
same `/app/book/…` URL into chat, channels, or a document also becomes a chip.
Link creation itself sends no calendar invitations; guests receive an invitation
when they book. Editing hours affects only that link. If another edit makes the
revision stale, the AI reads the latest settings and confirms a fresh proposal.
Identical retries reuse the saved link. Old pending booking review requests can
be dismissed so the agent can resume with conversational confirmation.

## Images in Cursor sessions

Paste a public PNG, JPEG, GIF, or WebP URL into a Cursor prompt. After sending,
the URL stays in the message and an image thumbnail appears; click it to open
the media viewer. Extensionless image URLs work too. Reopen the session and
verify the image remains visible. Check desktop and phone layouts.

Images attached as ACP image blocks are also forwarded. Each prompt sends at
most five images of up to 15 MiB each. HTML pages, SVGs, private or loopback
addresses, failed fetches, and oversized images stay as text links. Stop during
image resolution must cancel the prompt without starting a remote run.

## Image attachments and model selection

Attach images using the plus button, paste, or drop. Image-capable models receive
uploaded images as normalized inline content, including attachments from earlier
turns. Test an image-only prompt and a text-plus-image prompt, then follow up
without reattaching the image.

Text-only model choices show a description. In the composer’s + menu, only
**Add photos** is dimmed, with a tooltip beside the row using the model’s house
name (`"<Model> doesn't support images"`) on hover or arrow-key focus; selecting
it does nothing and leaves the menu open. Touch shows the reason as the row’s
second line instead. **Add files** remains available without a tooltip, and no
warning banner is shown. Pasted,
dropped, and picked images should be refused before upload; document attachments
and text should still work. If an image is already attached when switching to a
text-only model, keep the draft and image chip but disable Send until the image
is removed or a vision model is selected. Switching an existing image conversation
to a text-only model is rejected by the backend when sending, with guidance to
choose a vision model or start a conversation without images.


## Priority tier

The Agents card's Speed menu uses the in-memory runtime's advertised
choices. It labels `standard` Standard, `priority` or `fast` Fast (2× usage),
and `ultrafast` Ultrafast (6× usage). It hides when only one tier is offered.
These labels do not change the saved wire value. A model name never implies
Ultrafast support. Other chat composers keep their existing priority controls.
The preference is shared across legacy chat and native Macro agent composers.
Running sessions confirm a changed speed before sending; a rejected change
retains the draft and attachments.

Usage records follow the provider's delivered speed for each call, including tool
loops. OpenAI prompts exceeding 272,000 tokens use the long-context rate for that
call. Standard and accelerated rates have separate pricing keys.

### Booking settings, meetings, and reporting through MCP

All AI hosts, including MCP, also provide:

- `ReadBookingSettings`: full personal/team page, shared schedules, default hours,
  link settings and revision. Discover team IDs with `ListBookingLinks`.
- `UpdateBookingSettings`: save a complete profile at the read revision. Preserve
  unrelated settings; explain the proposal and quote the user’s later approving
  reply in `userConfirmation`, as with link authoring. Supports page text,
  schedule CRUD, default hours, link schedule assignments, duplication, deletion
  and enabled state. Shared-hours
  changes affect all referencing links; deleting a link keeps existing meetings.
  Use the existing confirmed create/edit tools for ordinary link authoring.
- `ListBookings`: complete meetings and answers in a half-open timestamp range.
  Narrow the range on overflow; do not treat an error as an empty report.
- `GetBookingRescheduleSlots` and `ChangeBooking`: discover replacements, move or
  cancel meetings, approve legacy pending requests, and record/clear attendance.
  Rescheduling requires the personal owner or team admin. Attendance also allows
  assigned hosts after confirmed meetings end. Changes can notify attendees.
- `GetBookingInsights`: inclusive local dates, IANA time zone, optional link/host
  filters, current and previous period metrics, daily/hourly trends, and link/host
  counts. Uses the same definitions as the visual Insights page. Meeting minutes
  measure scheduled duration; completion does not claim verified attendance.

These tools use the same domain permissions and booking lifecycle as the UI.

### Shared AI tools inside code mode

`GenerateObject` generates structured data from supplied context; `Decide` returns
named yes/no probabilities. Both can appear as ordinary expandable tool rows;
open the row to inspect the generated object or estimates. In code mode, the
same services are available through `macro.ai.structuredCompletion` and
`macro.ai.decide`. The program chooses what evidence to include in its final result.
Generation and classification do not edit a document. Use
`document.edit(instructions)` for an AI edit.

### Code-mode review stacks

A completed `PresentReview` ACP call shows saved email and calendar
reviews as their own visible cards in every agent chain, including Macro and
Cursor. The presentation returns “Presented to the user” immediately; it does
not wait for a response. Code and native tools use the same presentation path. These cards do not block the
chat composer. Their status is read from the session's review API, not reconstructed
from text claimed by the model.

In code mode, the blocking `SendEmail` and `CreateCalendarEvent`
tools are not advertised or available through lazy discovery. Email and calendar
drafts use these saved reviews instead. Presenting a draft must not produce an
`elicitation/create` request or leave the session blocked waiting for approval.
An already-running turn from before this change can still have an old elicitation;
changing the tool list does not resolve that existing request.

Only the review’s saved acting account, with session edit access, can edit or
submit it; historical reviews use the session owner. For an email stack, edit the
visible email, use **Next** / **Previous** to inspect other drafts, and choose
**Send** for the current draft or **Send all** for every pending draft.
**Send all** and **Create all** first show a confirmation with the selected count;
Cancel leaves the drafts unchanged. Confirming submits only that selected batch.
Multiple drafts appear as a deck with subtle card edges behind the active composer.
The position button opens a searchable list of recipients/subjects or event
titles/times. Only the active composer is mounted. A single email or event has no
deck header, position counter, navigation, or batch action.
Opening an email review imports its body locally without saving an edit.
Verify this with both Markdown and saved HTML: wait beyond the edit debounce,
then reload; neither open should write. Typing still saves, and sending an
untouched Markdown draft must save its rendered HTML before submission.
Navigation and batch submission save the visible editor first. In an import plan,
untick every source, tick them back, then approve immediately: the imported set
must match the restored selections. Repeat while the exclusion save is still in
flight. Approval waits for the latest edit and submits its saved revision; a
conflicting revision must offer **Reload saved review** without starting a write.
Completed and
dismissed items stay in the stack, with their saved state. Calendar cards reuse
the existing event composer and offer **Create all** for a batch. Once an item's
event is created (from the card or by the agent after approval), its preview
draws that event, in its calendar's color, in the draft's place once an
occurrence of it loads in the preview's window. Until then, or if the event
moved out of that window, the draft stays; a dismissed or failed item keeps the
draft too. Questions keep
the existing ACP `AskUser` interaction. Batch submission checks every selected
draft before starting any sends/creates, and waits for attachments still
uploading in the active email.
Invalid drafts remain editable; navigation opens the first draft needing attention.

Each saved change to a review (presentation, edits, decisions, finished sends)
logs a `_macro/review_updated` frame in its session, so in the session view the
card refetches only when a newer revision is announced, and statuses and drafts
set by the agent or another editor appear in place. A card with unsaved local
edits keeps them and offers **Reload saved review** instead. Cards shown outside the session view
(DM and channel activity) still poll while the review is preparing or has
pending drafts. A fetch that returns the card's own in-flight save is not a
conflict and leaves the editor focused.
A revision conflict or uncertain request shows **Reload saved review**. Reload
reads the saved version and discards the local edit; it never retries an external
send automatically. If the outcome is unknown, check the inbox/calendar before
attempting another send elsewhere. Review decisions produce durable system events
for the same review ID. The card refreshes in place, with **Responding** below it
until the agent starts its reply. This behaves the same on mobile. Approving an
import plan only starts its write, so no **Responding** shows until the write
ends; the card shows its final state and the agent's reply follows. Verify that
sibling pages keep their review order while writing and after completion, even
for a large plan staged together. A plan
still being made when it was presented also wakes the agent once it is ready.
An import review cannot be presented for a plan that failed, finished, or was
never made: the agent is told why (for example, the source lost access), and
nothing is saved or shown. If the plan fails while the review is being saved,
the review stays saved, dismissed with the reason, and is never shown. A card
whose plan fails after it was presented shows **Couldn't plan this import.**
with what happened (from the failure's kind, never the raw error) and
**Dismiss**, plus **Reconnect <source>** when the connection was revoked,
expired or unusable. Dismissing it keeps that line and shows no plan rows.
Approving a plan that is no longer ready (it failed, or a newer plan replaced
it) is refused on the card and in chat, and nothing is written.
A CRM deletion review (`crm_deletion`) is one card: the companies and people
the agent named, the counts and **Block mail from** choice CRM's **Delete**
asks with (counted as the acting account when it was presented), **Dismiss**
and **Delete**. Only **Delete** on the card approves it; a yes in chat is
refused, and the agent is told to point at the card. If the records changed
since they were counted, nothing is deleted: the card shows the new counts and
why, and waits for **Delete** again. After a deletion approved on the card, the
splits showing what went close and CRM reads again, as after **Delete**. With
`enable-crm-record-deletion` off, the card says deleting isn't turned on and
offers only **Dismiss**. If the CRM didn't answer a **Delete**, the card says
so and keeps **Block mail from** as sent until **Delete** again confirms it. A
review kind this app doesn't know shows a one-line notice instead of a card.
These events create no user bubble; events without an existing card use a
quiet timeline row.
The agent can read final drafts and confirmed outcomes through **GetReview**.
An exact silent response produces no assistant message or unread notification.
A decision in chat from the review’s acting account uses the same saved-revision claim as the card;
a system event cannot approve a review. Ordinary questions still use
the existing ACP question tool; they are not saved reviews.

For browser verification, inspect email stacks without clicking Send, or dismiss
a harmless draft to verify outcome context without sending. Confirm edits survive
navigation and page reload,
that a single draft has no stack controls, that a batch's picker finds drafts,
that chat remains usable, and that another account cannot submit. For a CRM
deletion card, name only throwaway records, and check that a teammate's
private record makes the agent's request fail instead of showing. Sending an email or
creating an event is a real action, including from a local app connected to dev.

## Agent reasoning effort

Open the unified Agents card to change Thinking or Speed, or press its model
name to open the model list. The complete card, list, keyboard, and phone-sheet
contract is described in [Agent reasoning effort](#agent-reasoning-effort).
See [effort capabilities](../architecture/agent-effort.md) for harness contracts.

In an open session, choosing a different model's effort confirms the model first,
then validates and applies effort. Wait for the selector to become available
again. If the model succeeds but effort is rejected, the new model remains
selected with its confirmed effort; the error is shown and no unsupported
setting is presented as accepted.

New conversations confirm selected model and effort settings before sending the
first message. If startup reports a rejected setting or timeout, the first prompt
has not been sent. See [effort capabilities](../architecture/agent-effort.md) for the harness
contracts and test coverage.

### Read another agent session

An agent-session mention or search result supplies the ID for `ReadAgentSession`.
The tool requires the viewer's normal session access and returns the latest 20
folded messages, including prompts, replies, tool activity, and failures. Pass a
returned turn number to read that turn instead. Messages are capped at 4000
characters; response and message truncation flags identify omissions. Terminal
failures are returned separately so long replies cannot hide them. The tool
row expands to show the returned conversation, runtime status, and archive state
on desktop and mobile. Legacy chat tools are absent from agent context; saved
legacy tool calls still render in historical conversations.

Use `ListEntities` with `includeTypes: ["agent_session"]`, `NameSearch`, or
`ContentSearch` to find sessions. `ListAgents` identifies available agents and
`CreateAgentSession` starts a conversation with the chosen agent; code mode uses
`macro.agents.list()` and `macro.agentSessions.createManaged` instead, which
also prompt an agent that runs on its operator's machine. Use
`ManageAgentSession` to rename, archive/unarchive, delete, prompt, or stop one.
Rename, archive, and delete require ownership; prompt and stop require edit
access. Prompt acceptance reports sent or queued, not completion. An uncertain
result must be checked by reading the session before retrying.

`ReadAgentSessionSharing` shows link, team, and channel grants;
`UpdateAgentSessionSharing` changes grants as the owner. Private persona
conversations retain their existing sharing restrictions. `ShareWithChannel`
can share a session into a channel. These tools cannot approve permission
requests on a user's behalf.

![Expanded session read with a terminal failure visible after truncated text](media/ai-chat/read-agent-session.png)

Agent-session system events appear as a single quiet row with a kind-specific
icon, an outcome summary, and relative time (hover for the exact timestamp).
Failures and unconfirmed outcomes use the error tone. Review events refresh
the existing card without adding a second timeline row when that card is
already in the thread. Import reviews add "Import plan ready" with the plan's
counts once planning finishes, and settle as "Import finished", "Import
failed" or "Import cancelled" with imported, failed and by-hand counts.
If database copies stopped partway through, the row also shows how many
database rows survived. Linear and Jira imports name their tracker ("Linear import plan ready · 40
tasks · 3 projects", "Jira import finished"). The row never shows the
report's error text. The row stays on one line and
truncates on phones.

The desktop Agents sidebar New menu offers Conversation, Work agent, Coding agent, and Routine. Conversation opens the existing composer; Work agent and Coding agent open the agent editor with that kind preselected, including when a runtime setup page was previously open. Routine opens its unsaved composer. Canceling creation returns to the existing management flow.


## Explicit memory and activity

Ask the agent to remember a nonsensitive preference, such as “remember that I prefer
concise answers.” It reads private memory, applies a revision-checked edit, and shows
an expandable **Update memory** row with the saved content. Expand it on desktop
and mobile to inspect the result. Ask to forget that preference and verify the
updated content no longer contains it. A rejected or conflicting edit must never
show Saved; reread memory before retrying a conflict.

Ask what you or a current teammate worked on in a date range to use **Read activity**.
Expand the result to see each report's granularity, dates, and text. Empty reports
mean no stored evidence. A user outside your current teams must be refused. Explicit
preferences are private and cannot be read by targeting another user.

Activity is generated for completed UTC days in the background. Local environments
require an intentional CLI refresh; ordinary memory reads do not invoke a model.

Opening a row clears its unread state immediately; direct details mark read when
ready. See [reading items](notifications.md#reading-items) for failure, keyboard,
mobile, and email inbox checks.

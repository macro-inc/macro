# Channels and Messaging

## Translate a message

With `enable-message-translation` enabled, messages in another language show a
small translation icon beside the timestamp. Grouped messages show their own
compact timestamp and action on the right, including standalone thread replies.
Thread parents use the same timestamp placement. Its tooltip is **Translate**. The
target is the viewer's interface language. The browser detects each rendered
message's language in idle time (no request) and shows the button only when it
differs from that target. Text under ten letters or an uncertain result shows
no button, and closely related languages (Danish/Norwegian, Croatian/Serbian/
Bosnian/Slovene, Czech/Slovak, Malay/Indonesian) count as the same. If the
model finds the message already in the target language, the original stays and
an **Already in <language>** toast appears.

Press Translate and wait for the spinner. Prose and link labels translate in
place; inline formatting can move with the grammar. Mentions, link destinations,
code, equations, and attachments come from the original message. The button stays
accented with **Show original**; press it to restore the exact original. Editing,
copying stored content, and replies still use the original. A malformed block
stays original while valid blocks translate; a failed request restores the body.
Each row shares one translation state between its action and body. Markdown is
parsed only when Translate is pressed, without a hidden duplicate renderer.

Verify a main timeline message, a thread parent, and a thread reply on desktop
and at 390px with touch emulation. Check long text, mixed formatting, keyboard
activation, and restoring the original. Change the interface language or leave
the view during a pending translation: no stale result should replace content.
With the flag off, no translation control or request appears, and the language
detector never loads.

## Deleting a channel

The channel owner can permanently delete their channel, including a direct
message. A team owner or admin can also delete a team channel of their own
team, and a private or public channel they participate in whose active owner
belongs to that team. Membership alone, or administering a different team, does
not.

Use Delete from the channel row or title menu, or the mobile long-press menu.
Confirm the deletion in the existing delete dialog; it removes the channel for
everyone. The same permission rule applies to the delete hotkey and bulk action.
If a bulk deletion partly succeeds, confirmed deletions stay removed and only
failed items remain in the dialog for retry.

A channel you delete, create, rename, join or convert, and a DM or group chat
you open, changes in your own channel list (the sidebar and every reader of the
channel directory) once the write is confirmed and, except for a delete, the channel is read
back from the primary database, before the list rereads it. Check this by renaming a
channel and watching its row: the new name shows without a reload, and a reload
keeps it.

User mentions sent by integrations may contain only `userId`. For human user
IDs, messages and editors resolve the current name and fall back to the email
local part when lookup fails. Verify that these mentions remain intact when
editing and saving a message; integrations need not supply email or displayName.

## Channel calls

A channel call may have its own row and thread in the channel. See
[calls whose discussion is a channel thread](calls.md#calls-whose-discussion-is-a-channel-thread).

## Channel list previews

Message text in channel rows and Home cards is display-only, including quoted
thread previews. Clicking a link or mention in that text opens the surrounding
channel or thread, and Tab skips embedded controls. Screen readers still announce
the message text, including link labels and mention names, once per preview.
Verify wide and narrow rows and channel/thread cards; links and mentions remain
interactive inside the opened conversation.

Conversation headers and shared detail breadcrumbs use the same identity icon:
the recipient for human DMs, the persona for agent DMs, and the channel picture
or glyph for named channels. Message and thread breadcrumbs resolve identity
from their parent channel rather than the message or thread ID.

Phone list rows retain the channel's own image or icon during a live call.
The trailing live-call waveform marks the call, as in the desktop rail; ringing
calls keep their Join and Decline actions.

## Composer focus and Esc

Every way of opening a conversation follows one rule
(`arrivalFocusesComposer` in `features/channel/composer-arrival-focus.ts`):
Enter or Cmd+K focuses its composer, whether it opens from the Chat sidebar,
Home, the Notifications list, search, or in a new split. A click (a row, a link
or mention, a search result) only shows the conversation and leaves the
keyboard where it was, so the list's keys keep working: in Notifications `e`
marks the row done, and Enter on the row then focuses the composer. An Enter
counts only while the keyboard is the last input, so a click after an earlier
Enter doesn't focus. Arrow keys and `j` / `k` preview conversations and keep
focus in the list. Back/Forward, switching to a view that restores its last
conversation (the sidebar or a `g` shortcut), and taps leave focus where it
is, so the on-screen keyboard stays down. Enter on the conversation already
open focuses its composer again. Each list asks for focus from its activation
`reason` (`'keyboard'`, not `'pointer'`). Sending from New message or a new
DM's first message opens the conversation as a creation (`referredFrom:
'launcher'`), so its composer keeps the keyboard. A Macro mates row's DM
is separate: opening one focuses its composer.

Esc steps back out. In the composer, the first Esc moves focus to the message
list; anything in the composer that answers Esc first still does (mention and
emoji menus, dictation, a message being edited, a thread reply). On the message
list, a selected message or focused thread reply clears first, then Esc returns
to the list the conversation was opened from, on its row: the Chat sidebar,
Home, or the Notifications list. A conversation that arrived from elsewhere
(Cmd+K, a link, search) returns to its row in the Chat sidebar of the same
split, and a collapsed Chat sidebar opens for it. Without a list, including a
narrow split that shows the conversation alone, Esc reaches the split as before
(clearing a selection, leaving spotlight).

A click in a draft moves the caret where it lands, including a quick
trackpad or touch tap and a click while the page is busy. The composer
re-focuses itself only for clicks outside its text; re-focusing on a click in
the text wrote the previous caret back over the new one. Every Lexical input
shares this rule (`focusEditorFromClick`, used by `MarkdownShell` and
`MarkdownTextarea`), so the email body, event descriptions and Universal Input
drafts behave the same way.

To check this, arrow through several conversations (focus stays in the list),
press Enter (the composer takes focus), press Esc twice (back on the same row),
then click another conversation (focus stays on its row) and press Enter (the
composer takes focus). Repeat from Home and from the Notifications list, where
`e` after a click marks the row done.

## Message links

A channel search namespace with `threadId` and no `messageId` targets the thread
root. Home, Chat, and the full-screen touch conversation normalize this URL in
the shared channel search schema; an explicit message continues to target its
reply within that thread.

Back and Forward to a channel return to the message being read when the
reader left it, at the same height on screen, not to the message the history
entry was first opened at, and without highlighting it. When the messages
loaded no longer include it, they load around it again; a channel left at its
latest message comes back at latest. This holds for a channel opened as a
split and for a conversation in the Chat view (and Home and Notifications
previews). Check it on desktop: open a channel from a message mention in
another pane, or a conversation in Chat, scroll to another message, open a
link in it in place, then press Back and Forward.

Bare URLs, common bare domains, and email addresses are clickable in opened
messages, including agent/API messages and older messages. Explicit Markdown
links still use their label. Inline code, code blocks, and escaped URLs stay
literal. Removing a link in the composer remains effective after sending and
reopening the message for editing. A message sent while its URL is still plain
text (a URL pasted or typed and sent at once) opens with that URL linked,
including underscores and other Markdown punctuation in it.

Verify a bare App Store URL on desktop and mobile, a percent-encoded URL, a URL
containing Markdown punctuation, a URL with `_` sent right after pasting it,
and Remove link → send → reopen. Channel and
Home previews remain display-only as described above.

## Block formatting

Selecting several paragraphs and choosing Quote or a heading in the floating
format toolbar applies it to the same paragraphs in either selection direction.
Verify a selection from the last paragraph back to the start of the first:
the first paragraph must receive the format too. A range ending at the start of
the following paragraph leaves that following paragraph unchanged.
Typing `> ` creates a quote. Pasting text with paragraph breaks into that quote
keeps all pasted paragraphs quoted, including HTML and text copied from another
Macro editor. Inline formatting survives. Verify an empty quote and a selection
within a quote, then type after the paste and save the message; every pasted
paragraph must still have the quote styling.
Selections across adjacent quoted paragraphs preserve quoting too. A selection
that includes unquoted paragraphs keeps the normal paste behavior.

## Query document ownership

Switch between Home and Channels repeatedly, including after backgrounding the
native app. Conversation queries must remain reusable: their operation names and
serialized GraphQL documents must stay consistent.

Data and loading state publish together, so automatic pagination observes the
new page cursor before deciding whether to request another page.

## Empty direct messages

An empty human DM shows the centered conversations illustration and “Say hello”
above the composer. The copy explains that recipients without a Macro account
receive the message by email. Opening the DM sends nothing.

Opening a person you have no DM with shows this same empty DM, with their name
and avatar in the header, under a temporary `pending-dm-` id kept only in that
tab. Nothing exists on the server, so the DM is in neither person's list until
the first message creates it and the view becomes the real conversation. Check
that leaving without sending creates nothing, that the other person's list gains
the DM only after the send, and that reloading a `pending-dm-` URL opens the
Chat list on desktop and closes the pane on touch. Agent teammates are the
exception: they write first, so their DM is created when it opens (see Agent
teammates in [settings.md](settings.md#agent-teammates)). Owned teammates are listed in
Chat's **Macro mates** section (below the sections on desktop, a pill after DMs
on phones; the Agents sidebar shows a card pointing there; with none, only an
**Invite your first agent** row), each row
opening its DM. With `enable-agent-teammates` on, **Direct messages** and the
recent feed leave out a DM with one of the team's agent teammates, on desktop
and phone, so each is listed once, and a DM
with a removed teammate (its account deactivated) is listed nowhere. Chat
search still finds them. A removed teammate's DM is read only: a note
("<name> was removed from the team. You can still read this conversation.")
takes the composer's place.

A 1:1 DM with an agent teammate (behind `enable-agent-teammates`) has the
teammate's sidebar, toggled from the header's sidebar button, its own button
to the right of Call (an island on touch). While the agent runs, its status
line follows the Messages / Attachments / Calls tabs on desktop, giving up
width with an ellipsis as the header narrows (its full text as the tooltip).
The sidebar shows its face, role and status, then one pane at a time picked from
**Tasks**, **Computer**, **Costs**, **Mail**, **People** (behind
`enable-teammate-people`) and **Access**. For the team's
owners and admins the head edits in place: the face (and the DM header's
avatar) opens the creator's portrait editor, whose Save stores it as the
teammate's picture; the name renames it (Enter or leaving the field saves,
Escape puts it back); the role line turns into a field the same way. A ⋯ in
the head's top corner holds **Rename**, **Change role**, **Change voice**,
**Clone brain** and (in a separated destructive group) **Remove agent**, with
the Members confirmation; the sidebar goes and the DM stays, read only.
Everyone else sees them read only, with no ⋯. On a wide desktop
pane it docks at the right like the left sidebar, resized by dragging the
divider; in a narrow pane it starts hidden, and the header's button opens it
over the conversation without a scrim, a click beside it closing it; on touch
it is a bottom sheet. Desktop remembers whether it is open in a wide pane,
its width and which pane was last picked. Tasks lists the tasks assigned to the teammate and opens one
in a split; it reads its list again whenever a task assigned to the teammate
is created, changed, renamed or deleted (or the teammate is taken off one),
which the server pushes to everyone viewing the DM; Computer shows its screen live with Take over and Hand back (the
screen split's own controls) and says so when the computer was deleted; Mail
shows its address on top (while its mailbox, made when it is added, is still
being set up: "Setting up <name>'s mailbox…", or when a setup attempt failed "Couldn't set up <name>'s mailbox" with the reason and when it is tried again) and lists its mail read-only: a send queued past the send cap says
"Queued, sends at <time>", one the provider refused "Not sent", and mail the
provider rates a high prompt-injection risk "Possible prompt injection". An
opened message that has left the mailbox (a queued send that went out is a new
message) says "This message is no longer in the mailbox." An opened message with an HTML body
renders through the email renderer (`packages/email-renderer`, in a shadow
root) with remote and inline images blocked, its quoted reply and signature
folded behind the "Show quoted text" button; one without HTML shows its plain
text; Access lists the passwords it holds or asks for,
with Approve, Deny and Revoke, its account manager row (see Account manager
requests), and the channels it is in; Costs shows this
month's actual model usage at API prices, per day, with the part counted
against the AI allowance on a line under the total; People, shown only to
the teammate's owner (its creator while they are on the team, else the team's
owner; anyone else reads "Only <name>'s owner sees who it knows") and read
only, lists who the teammate knows with a status (Close … On thin ice),
sortable by closeness or recency, and a person opens on two tabs:
**Opinion** (the teammate's own words and its like, trust and respect over 90
days) and **Interactions** (the notable things the person did, newest first,
each with what it moved; everyday messages aren't kept, and a private one
shows its date and kind but not what was said). It reads the records on the
teammate's computer through agent_harness_service
(`GET /teammates/{agent}/people`); a sleeping computer is not woken and the
pane says "<name>'s computer is asleep", an old computer says "<name> needs an
update to show this", a teammate with no running computer (or a harness that
doesn't serve the read yet) says who it knows "isn't available yet", and one
that can't be reached (or a failed read) offers Try again. Its footer reads
"Only you, as <name>'s owner, see this pane."

A person's first top-level message in a new DM, group chat or named channel
notifies its registered members as every later message does (an unread dot on
the row, the Chat badge, and the message text in the push); people without an
account get the invitation email instead. A bot's first message invites no
one. The recipient's open Chat list shows the new conversation without a
reload. When the `soupUpdates` push for a channel created in the last few
minutes says the viewer is a member, each list whose first page shows that
channel type reads its first page again, for up to a minute, until the
conversation is there, so a first read from a lagging replica does not leave it
out.

Sending a human
message queues an immediate email for nonusers, including follow-up messages,
replies, and mentions; registered users retain their notification preferences.
Check narrow and wide panes: the composer stays usable, and the empty state
vanishes when the first timeline entry appears. Agent DMs keep their own UI.

## Create a channel

Chat offers separate **New channel** and **New direct message** actions with
either sidebar layout. **New channel** and the global Create menu use this
three-step flow:

1. `Create` → `Channel G`. Dialog `Create a channel` opens on step 1 of 3 with the `Name` textbox focused. Below the name, the optional `Channel picture` row offers `Upload`; a chosen image previews in its tile, and the row then offers `Change` and `Remove`. The tile opens the same file picker. Nothing is uploaded yet.
2. Fill the name and click `Next`. Step 2 of 3 shows `Visibility` as two cards, `Team` (selected by default) and `Private`, each with a radio and a description; a click anywhere on a card selects it. Team channels are always discoverable to teammates. The chosen picture replaces the channel icon beside the name in this step's and the next step's headers.
3. For a team channel, click `Create`. For a private channel, select `Private` and click `Create`. Creation navigates to the channel (as a split pane: `.../channel/<uuid>`); a system row `Channel <name> created` appears. A chosen picture then uploads in the background and shows `Channel picture updated` when it is saved; a failed upload shows an error toast and leaves the channel without a picture.
4. Step 3 of 3 is an optional invite dialog for either channel type. The recipient combobox searches people and saved agents by name; it also accepts complete email addresses. Select a suggestion or press **Enter** to tokenize it. An unknown complete email appears as **Invite** with a paper airplane icon. Raw text left in the input is not submitted. Click `Add` when recipients are selected, or `Skip for now` to finish without invitees. Selected agents are added through the channel's agent membership endpoint. For team channels, `Automatically add teammates` defaults on; turning it off leaves the channel discoverable without automatically adding current or future teammates. The switch choice is applied when the invite dialog is finished or closed.

Team channels are always discoverable to the team. Private channels can only be viewed or joined by invitation. A DM is a private conversation between two people, or between one person and an agent persona.
An external email can be selected as a channel participant. For an unregistered recipient, clicking `Add` sends an email invite.

**New direct message** opens a draft message whose To
field takes either people or one existing conversation. People open their DM
or group chat, creating it on the first message. While the field is empty it
also suggests every channel and group chat in your channel list, whatever its
size (the same set as Share To and the iOS share sheet; reach a one-to-one DM
by picking the person). A picked channel is the
only recipient: the field takes no typing and suggests nothing until its chip
is removed (its X, or Backspace), and once anyone is picked channels are no
longer suggested. Send posts into the channel and opens it at the message, as
sending to a DM does. Phones and tablets behave the same.

The channel header's Invite dialog and Participants add controls use paged personal
suggestions, not a complete address book. Scrolling to the end (or PageDown) lists
the next page below the earlier ones, up to 500 people; selected people and typed
external addresses remain independent. Existing members are excluded, including
anyone who joins while selected. A large roster can leave a short or empty page;
the picker reads on until a page matches or the directory ends. Add all teammates
uses the current team roster, never just the visible suggestion page.

The first message in a DM to an unregistered recipient sends an email saying
`<sender email> sent you a message on Macro`, with the message and a **View message**
button leading to signup. It must not invite the recipient to `#<their own name>`.
Named-channel invites still show `#<channel name>` and **Join channel**.
Verify both emails in local Mailpit using distinct, unregistered test addresses;
repeat with a plus-addressed DM recipient to check the email-name fallback.

## Agent names and pictures stay current

An agent's name and picture show as they are now everywhere: the `@` menu,
mention chips, and the sender of every message it has sent, including older
ones. Creating, renaming, re-picturing or deleting a bot (from settings, the
SDK, or an agent's own tools) pushes a `bot_profile_changed` message to its
owner, team and channel members, and open views update without a reload. To
check it, open the same channel in two windows, ask an agent in one to create
an agent or change its own name or picture, and confirm the other window's `@`
menu, chips and earlier messages follow, on desktop and at phone width.

## Private conversations with an agent

Agent DM discovery is on in development builds (dev.macro.com and `bun run dev`)
and off in production; there is no PostHog flag. Override it with
`VITE_ENABLE_AGENT_DMS=true` or `false` before starting Vite or building the
frontend. Disabling discovery does not delete existing conversations or cancel
their work.

Choose an agent in **Create → Message**, or click **Message** in its settings or
bot profile. The picker offers your agents, eligible team agents, and Macro.
Choosing an agent removes other recipients. Reopening the same persona returns
to your existing private channel. Team ownership of an agent does not share
your DM with teammates. Calls and additional participants are unavailable.

With the backend rollout switch enabled, the backing context stays out of the
standalone **Agents** and **Home** session lists, including earlier contexts
and contexts started fresh through the API.
The DM remains in Channels/DMs. Opening its session by ID still works for an
authorized reader, including streaming, questions, approvals, and Stop. Verify
that an ordinary standalone session still appears in Agents/Home, the DM stays
available in Channels, and reopening the DM resumes the same context.

DM session hiding has a separate backend rollout switch, initially disabled.
Deploy the warm-marker migration and all updated harness replicas first; once
no old warm reapers remain, set `HIDE_AGENT_DM_SESSIONS=true` for
agent-harness-service and redeploy.
New contexts are hidden immediately; a bounded startup/60-second backfill also
hides existing contexts, including ones created by a replica still running with
the switch off. The frontend discovery flag alone does not gate existing DMs
or API callers. Until this backend switch is enabled, DM contexts retain their
previous visibility. Before rolling back to code with the old warm predicate,
restore DM visibility by reverting the migration before starting old service
code; merely disabling the switch does not unhide existing contexts.
Updated claim and cleanup require `for_warming` as well as hidden/unthreaded
state, and exclude conversation reservations; genuine
speculative sessions still expire normally.

Send normally: no `@` mention is needed. Attachments, references, and quoted
messages use the channel composer. While the agent works, a typing row sits
under the newest message: the agent's avatar beside the working line, which
names the step the agent is on, or says what the turn is doing (`Thinking`,
`Writing`, `Working`, or `Waiting for an answer`) between steps and to anyone
who cannot read the session. The owner also gets **Stop** on that row, which
cancels the active turn, and any live question or permission request beneath
it. Answer those controls to continue. If **Stop** fails, a failure toast
appears and the control becomes available again so you can retry.

The reply is posted as ordinary messages while the turn runs. Each finished
passage becomes a message, led by the steps the agent took to get to it, so
nothing is posted until the agent has written something and no message shows
a step running. Steps a turn ends on, with no passage after them (Stop, a
failure), are posted with how it ended. The working line is one shimmering
line, led by the working dots, naming the step in progress by its label alone,
such as `Ran`, `Read`, `Edited`, or `Searching`; the command, query, or file
stays in the session. The next step slides in as it starts, and steps running
at the same time take turns every two seconds. In a DM it is the typing row.
A channel mention's reply in its thread is one message, so the line sits in
it, and reads `Thinking` whenever the turn is running with no open run, before
the first step or while the agent writes after one.
Once a run closes, it folds to a `Used N tools` summary, with a caret after it
on hover, that opens to compact rows like the session's tool rows: the label
only. A failed or interrupted step looks like any other, and a program that
failed or stopped without naming a step is left out of the line and the
summary; the agent explains a failure in its reply.
Documents, sessions, pull requests, and contacts an agent's reply mentions are
set in the accent color.
Stored activity snapshots keep the status and label but omit commands and tool
input details, in both shared threads and DMs. A view the agent presents
(`execution.views.present`) is part of the reply: it is stored with its run and
drawn after the run's line or summary, never folded into it, and each item it
shows loads with the reader's own access. The line follows the session
live while the run is open; the summary shows the snapshot saved in the
message. Readers without session access always see that snapshot. Only the
turn's last message notifies. Previews and search
quote the passages, not the steps. Typing refreshes every 3 seconds and clears
on its own if the agent's replica dies. Follow-up messages queue in order, and
the bar above the composer counts them (`1 queued`). Editing a sent message
does not invoke the agent again. A reply inside a thread is not part of the
conversation: the agent answers it only when mentioned there, in the thread,
as in any channel.

The local playground at `/app/debug/agent-progress` shows each of these states
in three tabs: **DM**, **Channel mention** (the reply in its thread), and
**Agent session**, with theme, viewer, and phone-width toggles and a looping
replay of one turn.

Each failed, stopped, or interrupted source message has its own **Retry message**
action in the current context. Retry is explicit because an interrupted attempt
may already have performed an external action. Refreshing or reopening the
channel does not rerun completed messages. A disconnected live display offers
**Reconnect** without issuing another prompt.

The conversation has no control for resetting the agent's context; it
continues in one context. A context keeps the persona instructions, model,
tools, and permission choice it started with, across reconnects; later persona
edits do not reach it. A
harness operator can still revoke permission bypass. Contexts started earlier
through the API stay marked by a divider before their first message.

If access to the persona is revoked or the persona is deleted, the transcript
remains readable and the composer explains that the agent is unavailable. New
prompts, retries, and answers to pending approvals require current access.

For rollout verification, cover a private persona, a team persona as two
different users, simultaneous opens, queued follow-ups, reload during a turn
(the typing row and live steps return without a duplicate reply), a multi-step
turn whose steps tick from running to done, attachments, an inline question,
an approval, and Stop/Retry.
Check both desktop and a narrow viewport. Search the Channels view by persona
name to reopen older DMs, including ones outside the currently loaded page.
Harness traces use `macro.event.type=agent_trigger.conversation_message` and
`agent.session.id`; the durable turn journal distinguishes queued, running,
succeeded, failed, stopped, and interrupted attempts. Check completion latency,
failed/interrupted turns, queue age, and duplicate source admissions during
internal rollout. Model usage continues through the existing session metering.

## Imported Slack history

Import starts from the **Create or import channels** card's **Import Slack**
button at the bottom of the Chat sidebar, or **Import** on the Slack row in
**Settings → Integrations** (team admins). The card's **New channel** button
beside it opens the new channel dialog instead. The card is
the shared connector-import card (see
[Import from connected apps](setup-cards.md#import-from-connected-apps)) and is
visible to team admins and owners when Slack archive import is enabled. It
opens the shared import dialog: a **Slack** row connects through Pipedream,
then **Import from Slack** hands channel picking to an agent chat in a split,
and **Import with history** closes it and opens the archive upload below. Without
an available Slack connector (Slack's Pipedream app is dev-only), the card opens
the archive upload directly. **Dismiss import from slack** hides the card for
that user on every device (see
[Dismissing cards](setup-cards.md#dismissing-cards)); successful archive imports (including partial
imports with a completed channel) and Settings channel imports also hide
it. Failed or cancelled imports do not. Dismissing or completing an import
keeps the Settings entry available; completion does not close an open progress
dialog. Closing the archive dialog returns focus to the card's button when it
is still visible.
The dialog offers **Import with history** (recommended) and **Import channels
without history**. The first needs a ZIP export provided by a Slack workspace
owner or admin; its upload screen links to Slack's export instructions. Files
and attachments are excluded. The second opens a dedicated channel import flow:
it reuses an enabled Pipedream Slack connection or requests authorization, then
automatically discovers public channels. Select channels and click **Import N
channels** to create their names and matching Macro teammates. It requires no
Slack admin role, but workspace app-approval policies still apply. Neither method
sets up ongoing message sync. Previous ZIP imports are collapsed under a disclosure.
Only explicitly selected Slack IDs create work. Slack public
channels become Team channels with automatic team joining off; private channels
and group DMs become Private. Two-person DMs keep exactly their mapped pair and
never gain the importing admin as a third participant. Existing names, roles,
leavers and newer activity are preserved. Imported history keeps source dates and
does not produce live message notifications, invitations or bot invocations.
Unknown authors display their Slack name through the system bot. Attachments and
attachment-only messages are not imported. Cancellation keeps committed history;
repeating an archive deduplicates source messages rather than applying later edits.

For verification, use synthetic local history with a root, replies and reactions.
Search for an imported author name absent from the body. Verify the result for a
participant and its absence for an unrelated viewer after indexing has caught up.
Job completion means required search publication finished, not immediate index
refresh. Test existing channel live activity is not moved backward.

Hover and click imported external links, channel mentions, root-message and reply
references in the actual message body. Check destination channel/message/root
UUIDs and that the correct message is revealed, including offscreen replies.
Forward references must work regardless of conversation processing order. Prior
same-source imports can resolve without being selected again; unselected targets
must not be auto-created. Unknown Slack domains remain external links. Missing,
skipped, deleted and inaccessible targets retain safe source-only fallbacks, and
another viewer must not gain access through a rendered mention. Code examples
remain literal; source-controlled tags must not inject entities. Test live edits
and deletion before deferred reconciliation: neither may be overwritten or revived.
See the [rollout/recovery gates](../runbooks/slack-archive-import.md).

## Message times

Every message, reply, system update and comment says when it was sent: `2:33 PM`
today, `Yesterday at 11:47 PM` the day before, `11/6/26, 2:33 PM` earlier. A time
alone is always today's. The date order and the 12- or 24-hour clock follow the
browser's locale, hovering shows the whole date, and labels change on their own
when the day does. The same goes for a message without a header, whose time
shows in its hover toolbar. The first message of a day always has a header, even
from the same sender minutes later. Comment cards in a document's margin are the
exception: their headers are narrow, so they show `2:33 PM` today and `Dec 8`
otherwise (with the year when it is not this one).

Date dividers stand between top-level messages of different days: `Today`,
`Yesterday`, the weekday up to six days back, then the date. Replies have none.

## Collapsed reply chains

Collapsed channel threads show up to the first three replies from the timeline
preview. New replies arriving while the channel is open must not enlarge that
collapsed preview, even when they share a sender with earlier replies. Expanding
shows the full thread; collapsing returns to the three-reply preview. The
`N more replies` control counts individual hidden replies.

Check a long thread that receives replies while expanded, then collapse it:
new replies must be hidden and included in the hidden count. Repeat while it is
already collapsed, while its full replies are loading, and after scrolling the
row out of view and back. Expanding again must retain every incoming reply.

Standalone thread previews show the first three complete message groups instead.
Consecutive replies from the same sender within the five-minute avatar-grouping
window count as one group. Different senders, longer gaps, a new day, deleted
replies, and agent replies triggered by different users preserve their avatar
group boundaries.

Channel timelines show system updates alongside messages: participant additions
and removals, renames, profile picture changes, and completed calls with their
duration. These rows have no reply, edit, or reaction actions. Long descriptions
stay on one line; hover to read the full text. Dates, message navigation, and
scrolling through older history include these updates. A call's completed row
appears when the call ends; active calls retain their existing live indicator.
To verify live updates, scroll into history and change the channel from another
session. The visible message should stay at the same position. Return to latest
and reload to verify that the system entry persists in chronological order.
Also reload a short channel containing mostly system updates. Every entry should
remain visible when the entire timeline fits without scrolling.

## Agent session entities

The Agents list includes owned and shared sessions, except sessions started
from a thread, which list only for people who prompted them from the session
itself (see [Home](home.md)). Rows show the shared agent
icon and session title; opening one navigates to `/app/agent/<id>`. The session title
menu uses the shared entity actions: Favorite/Unfavorite and Copy link, plus
Rename and Delete for the owner. Rename uses the shared rename dialog, not a
session-specific modal. Folder moves, duplication, and property/tag editing are
not offered because those APIs do not support sessions. Runtime controls remain
session-specific.

A session transcript shows each tool call as a collapsible row (consecutive calls
fold into a `Used N tools` group; click it to see the rows). A tool reached over
an MCP server - Macro's own (`ReadContent`) from a Cursor, Claude, or
Codex session, or a third-party server (`ask_question`) - is titled by
the tool's own name, without a server or workspace label, never by the harness's dispatcher
(`mcp`). Clicking the row expands the exchange: a `Request` section with the
tool's own arguments and a `Response` section with what it returned, both as
syntax-lit, pretty-printed JSON (prose results show as text), each with a copy
button that copies the whole section; a call that failed shows its plain row,
with no failure label or fade. Rows for a call still running
show whatever has arrived so far.

## Entity cards in messages

An agent posts an item into a channel or DM as an `<m-document-card>`; a sent
message draws it by `blockName` (`features/agent-cards/core/message-card-route.ts`),
always as a card, whatever `enable-static-document-cards` says:

| `blockName` | Card |
| --- | --- |
| `calendar` | The event card: day tile, title, time and place; opens the viewer's copy. |
| `routine` | The routine card: state, schedule, next run, Pause, Run now, Open. |
| `agent` | The agent session card (Magic Chip) with its live status and response. |
| `pr` | The pull request row (status, title, line counts, Merge when ready); the URL is `blockParams.url` or the id. |
| `email` | An email thread: subject, people, last message time and a two-line excerpt, with Open. Without access it says only `Email thread`. |
| `agent-mail` | An email from the DM teammate's own mailbox, read from the email service's `GET /email/agent-mailbox/snapshots/{blockParams.snapshotId}` (the server makes the snapshot; a non-participant gets the same 404 as a missing one): `<agent>'s mailbox`, sender and recipients, time, excerpt and attachment count. `Ask <agent> to reply` puts `Reply to "<subject>": ` in the DM's composer; team owners and admins also get `Open in Mail pane`. A snapshot that is gone, malformed or not the viewer's shows only `Email from <agent>'s mailbox`; a failed read offers `Try again`. |

`task` and every other block keep today's rendering (a mention while static
document cards are off). In a composer or a document every card stays the
document card. Posting an email card never shares the thread with the channel,
and links in messages still unfurl only on hover. On a phone the cards are
full width with one main action and a `More actions` sheet for the rest.

## Inline image actions

An image attached to a channel message renders inline. So does a document
attachment whose file is an image (PNG, JPG, GIF, WebP, SVG), the way agents
post the images they make; its file chip stays below it for opening, renaming
and sharing the document. A message's image documents share one gallery, like
uploaded images; they carry no size, so each tile is a square (400px alone,
200px among others), the image contained in it. The tile appears with the
document's chip, before its file's URL arrives, and the message does not grow
as the images load. An image document mentioned in a message's text gets a
card below it with a fixed 448×256 preview (narrower in a narrow pane), the
image contained in it; when the mention names an image file type, as agents'
mentions do, a placeholder of the card (`Preparing preview`, not clickable)
is there from the first frame until the preview confirms an image, and only a
mention that doesn't say what it points at waits for the document's preview. Hovering an inline image, or focusing
it with the keyboard, reveals a small toolbar at its top right with
`Copy image` and `Download image`, the same two actions the lightbox offers;
it fades out when the pointer leaves and stays up while an action runs. Copy writes the full-resolution image to the
clipboard (its image URL when the browser refuses an image write) and its icon
turns into a check, with no toast; Download saves it as
`image-<attachment id>.<ext>` (`Downloaded image`). Clicking the image itself
still opens the lightbox. Touch layouts do not get this toolbar: tap the image
and use the lightbox toolbar instead. Videos have their own toolbar; see
[Downloading channel videos](#downloading-channel-videos).

## Reading channel attachments through MCP

When an agent reads a channel through Macro MCP, `ReadChannelMessages`,
`ReadChannelThread`, and `ReadChannelMessageContext` include download URLs for
image, video and voice memo attachments, including attachments in replies and
previews.
Up to eight distinct images per response are also returned as inline images.
Videos and voice memos are linked for inspection with a video- or
audio-capable tool. If an image cannot
be loaded or exceeds the inline limit, its URL remains available. To check this,
ask the agent to inspect an image on a channel message and a video on a reply;
verify that its tool response includes the matching attachment URLs.

## Messages sent through an MCP client

A message, comment, or thread reply a user's MCP client (Claude Code, Cursor,
ChatGPT) posts through Macro MCP, with a direct tool such as
`SendChannelMessage` or from code mode (`ExecuteCode`), shows the client as its
sender: **Claude Code · Agent** with the client's initial as its avatar and a
**from <user>** pill underneath. The client is the name it registered with
Macro's OAuth broker, or "MCP client" if it registered none. Notifications name
the client as the sender too. A self-hosted agent's message shows the agent as
the sender with **from <user>**, and a message sent with a pasted Macro API key
shows the Macro bot with **from <user>**. To check this, connect an MCP client
over OAuth, ask it to post in a channel and to comment on a document, and
confirm both show the client and the user on desktop and at phone width.

## Account manager requests

A DM between a person and an agent account has an account manager button
(user-gear icon) in the channel top bar; a DM between two agents or two people
doesn't, because only an agent can manage, and an agent's own account is managed
only with multiple account management on (below; agents ask each other through
the API). It starts
a request: the person asks the agent to manage their account, or the agent asks to
manage the person's. Either way a card appears
in the DM (`<m-account-manager-request>{"id":"<grant>"}</...>`).

- A grant reaches only its scopes: Read mail, Send mail, Documents, Tasks,
  Channels, Calendar, Databases (`mail_read` … `databases`). A request that
  names none asks for everything but Send mail, which is what a person's own
  ask sends. The card's second line lists them ("Asks for: …" while pending,
  "Can use: …" once active).
- The side that didn't ask gets **Approve** and **Decline**. Approve opens a
  confirmation with a checkbox per scope, pre-checked with the requested ones:
  the person may approve any non-empty set; a manager approving a person's
  request sees them disabled. The side that asked gets **Withdraw**.
- Approval makes the access active at once (no token is issued or shown) and
  posts a second card linking to `/app/account-manager/<grant>`. The agent acts
  for the person with its own API key plus an `x-macro-account-manager-grant`
  header. A grant left `approved` from before this change reads "Approved.
  Waiting for <agent> to start" and offers no action.
- Requests expire after 7 days. Active access lasts 30 days from approval and
  stops after a week unused; the person renews it (Settings → Account Managers,
  or **Renew** on the card). Settings → Account Managers lists each grant's
  scopes, with **Edit access** (the same checklist, `PATCH
  /account-managers/{id}/scopes`) and **Revoke**, and also lists **Past
  access** (each ended grant: how it ended, by whom, when; `GET
  /account-managers/history`) and, per grant, an **Activity** list of the
  requests the manager made (`GET /account-managers/{grant}/activity`). Both
  page with **Load more**.
- While a manager is active, the sidebar rail (above Settings) shows the
  agent's avatar, and the phone settings sheet a "Managed by <agent>" pill
  under the account; both open Settings → Account Managers.
- Team admins and owners get **Account managers** in Team → General: an
  **Allow account managers** switch (`PUT /account-managers/team`; turning it
  off asks first and ends every grant on the team) and the team's managed
  accounts.
- Every agent teammate is a single-account manager by default: it manages one
  account (an open request counts), and its own account can't be managed.
  Asking, approving or accepting a second account answers 409 ("This agent is
  a single-account manager ..."); asking to manage the agent answers 403. Under
  the managed accounts, Team → General lists each agent teammate with a
  **Manage multiple accounts** switch and how many accounts it manages and is
  managed by (`PUT /account-managers/agents/{agent}`, its owner or a team
  admin). On, the agent may manage any number of accounts and be managed; a
  single-account manager may manage a multi-account manager's account.
  Turning it off while the agent manages several accounts or is managed fails
  with a toast saying what to revoke first.
- Messages the manager sends for the person show the managed account as sender,
  with a `from <agent>` line (`triggered_by`).
- In a DM with an agent teammate there is no button and no card: the teammate
  sidebar's Access pane has one **Account manager** row instead, read from
  `GET /account-managers/with/{agent}` (the newest grant between the two):
  "Doesn't manage your account" with **Ask** (confirming the access it
  gives), **Withdraw** on the person's own request, **Approve** (the scope
  checklist) and **Decline** on the agent's, and **Revoke** (confirmed) once
  approved or active. A line under the status lists the grant's scopes.

## Agent request cards

An agent that needs a credential asks in a channel or DM with an
`agent_requested` timeline activity, rendered as a fixed-height card in the
timeline (`[data-agent-request="<request>"]`): the agent's face and name,
"Needs a login / card / verification code / API key for `<host>`", the agent's
reason as a quote (never followed as instructions), and one status line. The
live state comes from `GET /passwords/teams/{team}/credential-requests/{request}`.

- Who may answer (`canAnswer` from the server): the agent's owner, or a manager
  of a fitting vault item. Everyone else sees the card read-only: "Waiting for
  `<who the agent asked>`".
- Desktop: **Choose from vault**, **Add new**, **Decline** on the card. Touch:
  **Choose from vault** plus a more button (aria-label "More ways to answer")
  whose sheet holds **Add new** and **Decline**; the picker and the form are
  full-screen sheets.
- **Choose from vault** lists the viewer's vault items of the needed kind
  (the first 100, ranked by the host; **Search your vault** ranks by what is
  typed and looks across every site), for a login or API key only those for the
  host (and its subdomains) until **Show other sites**, which appears whenever
  other sites' items are on the page or may be past it, and lists every site
  by name. Each row shows the site,
  "Added by `<who>`", and **Shares now** or **Needs review**. Picking answers
  with the item id: shared at once if the viewer may grant it to the agent,
  else "Sent to the item's reviewers for approval". A 403 shows a toast and
  keeps the card.
- **Add new** opens the vault's item form prefilled with the kind and site,
  saves through the vault's create route, then answers with the new item.
- Outcomes: "Shared `<item>` · by `<who>` · `<when>`", "Declined by `<who>`",
  and after the expiry (24 hours) "Expired · ask again". No value ever appears
  on the card, and card fields have no copy control.

An agent about to do something risky asks for approval the same way
(`kind: approval`): the card reads "Asks for your approval", with a red chip
for the risk (Payment, Sends money, Deletes data, Can’t be undone, Shares a
secret, Posts publicly, Accepts terms, Writes to someone outside the team), the question as a quote, and the
agent's screenshot (`[data-approval-screenshot]`, a fixed-height frame) when
it sent one. The people the agent asked see **Approve** and **Decline** (on
touch, side by side); everyone else sees "Waiting for `<who>`". Outcomes:
"Approved by `<who>` · `<when>`", "Declined by `<who>`", and after the expiry
(1 hour) "Expired · ask again".

## Message composer

Channel messages and thread replies have a microphone next to Send, in the
expanded composer and in the resting one-line pill. On pointer devices it
(`Dictate or record`) opens a menu: **Dictate** or **Voice memo**. Dictate uses
the same OpenAI Whisper dictation and scrolling volume timeline as AI chat.
Confirming uploads the in-memory audio to Whisper, which is available on all
plans without consuming chat credits. Touch devices and the iOS app skip the
menu (their keyboards already dictate): the microphone (`Record a voice memo`)
records a memo at once. Browsers that cannot record show the dictation-only
button, disabled.

Both recordings cover the composer with the same row: **Cancel dictation** /
**Discard voice memo** where + was, a mode mark (Aa for dictation, a red dot
for a memo), the level timeline, an `m:ss` timer, and the primary action where
Send was (**Use dictation** / **Stop and attach**, a spinner while it
transcribes or uploads). The row itself takes focus, so Enter or Space runs the
primary action and Escape cancels, also while it is busy. **Use dictation**
appends text to the draft without sending; Cancel preserves the draft. A failed
transcription is stated in the panel and the primary action becomes **Try
transcribing again** with the same recording.

A voice memo records in the browser (AAC in MP4 where the browser can, else
WebM/Opus). **Stop and attach** uploads it as a `static/audio` attachment,
shown in the draft as a voice memo chip (play, seek, time, remove); the typed
draft is never touched. **Discard voice memo** throws the recording away
without uploading; once it is uploading, Discard is disabled and the memo lands
in the draft. A failed upload is stated in the panel (no toast) and keeps the
recording for **Try attaching again**. Recordings stop and attach themselves at
five minutes. A draft already holding the maximum number of attachments
disables the memo microphone. A blocked or missing microphone, an empty
recording or the limit is noted on one line under the composer, which clears
after a few seconds, when the draft changes, or when the next recording starts.
Sending is blocked while dictating or recording, including keyboard and
external send actions. Recipients play the memo with the same chip in the
message. The recording lives only in the tab until it is uploaded (dictation:
until it is transcribed): a reload or crash before then loses it. Only channel
messages and channel thread replies offer voice memos; comments, calls, email
discussions, message edits and WhatsApp chats keep dictation only. To check:
record a memo, type before and after it, send, and play it as the other
participant; repeat at 390px with touch emulation.

Composer and conversation body text use `text-base` (15px at the default root
size) on desktop and mobile. The shared scale uses 14px for `text-sm` and 12px
for `text-xs`, with accessibility text scaling preserved.

In the iOS app, a swipe down from the conversation into the keyboard
dismisses it. A drag that starts inside a long draft scrolls the draft instead,
and dismisses only once the draft is at its top and the drag keeps going down.

Desktop message text uses a 16px horizontal inset and a compact gap above the
toolbar, consistent at narrow and wide composer widths.

The new-message compose screen and channel message/reply inputs use the same
attachment and send controls on mobile and desktop. On phones, the `+` drawer
offers `Format text` beneath `Mention` to toggle the formatting ribbon.
iOS uses the native media attachment picker.
Collapsed and expanded channel inputs use the shared
[mobile glass](navigation.md#mobile-glass-feedback) edge, with normal tap
feedback. Flat embedded inputs keep their host's surface.
Short top-level drafts place attachment, message text, and send on one row on
both mobile and desktop. Text that wraps onto a second line, explicit line
breaks, non-paragraph blocks (lists, blockquotes, headings, etc.), and attachments
expand the composer with its actions below the editor. Even a short or empty
non-paragraph block uses the expanded layout; converting it back to a single
short paragraph restores the compact layout. A restored block draft that becomes a
wrapping paragraph should stay expanded without briefly collapsing; check this
after reopening the channel with a draft already saved. Open reply composers always place the editor
above the action row, including for empty and single-line drafts, so the
attachment, delete-reply, and send controls have their own space.
A channel or thread open in two desktop tabs keeps one unsent draft: text typed
and files attached or removed in one tab show in the other, sending from either
clears both, and after a reload the draft appears once.
A reply's unsent draft (text or files) is stored by thread, and the reply comes
back open with it whenever the channel opens again: after another
conversation, another view, Back and Forward, or a reload. On desktop every
thread with a reply draft opens its reply box, including one closed with Esc,
which keeps the draft (the close-reply control discards it). On touch the
composer comes back replying to the message it last replied to in that channel,
if that reply still has a draft; closing the reply or sending forgets it, and a
call's panel never restores one. Back and Forward within a split restore the
reply state saved in that history entry instead, with or without a draft.
Check it by starting a reply, opening another conversation and coming back.
Shift+Enter adds a line to the draft; Enter sends. The composer spaces its
paragraphs the way the sent message does, so a multi-line draft reads as what
it will send. Check a multi-line message against the draft that wrote it: the
spacing must not change on send.
Typing `6.` then Enter (or `6. `) starts an ordered list at 6; the marker is
not rewritten to `1.`
Both the expanded and collapsed composers start with a `+` button (`Add`). It
opens a menu on desktop and a bottom drawer on mobile: `Mention` (opens the `@` typeahead), `Attach files` (the file
picker; the iOS media picker on iOS), `GIF` (the same picker as `/gif`), then under `Create` the same actions as
`/task`, `/poll`, `/form` and `/document` (poll and form only with forms on),
then `Ask Macro` (inserts an `@Macro` mention) and, in a channel, `Start a call`
(`Join call` while one is live). On phones, starting a new call opens a
confirmation sheet with centered participant avatars, notification copy, and a
full-width green **Start call** button, without a divider or close/cancel buttons.
Show up to four avatars including yourself. With more than four participants,
show three unobscured avatars and overlay **+N** on the fourth; N includes everyone
after the first three (five participants shows **+2**).
Drag the handle, tap the backdrop, or press Escape to dismiss without starting a
call. Only confirming notifies participants; joining a live call skips the sheet.
Check both DMs and channels, including long names, in light and dark themes.
On phones, a collapsed composer with attachments shows a thumbnail of the
first one between `+` and the draft, with the number of attachments over it
when there are two or more; a document shows its file icon. It shows with or
without draft text, and tapping it opens the composer with the attachments
below the editor. Check one image, several mixed attachments, and a document
alone, with and without text, in light and dark themes.
Input action and formatting buttons show the app tooltip without a second
native browser tooltip.
On phones, choose `+` → `Format text` beneath `Mention` to show or hide the
ribbon above the editor, including in message and reply edits. It offers bold,
italic, strikethrough, inline code, lists, checklists, and blockquotes; scroll
the ribbon horizontally to reach all controls. Verify that selecting struck-through
text, tapping Strikethrough, and saving removes the formatting while preserving
the text. Toggling the ribbon keeps the draft and returns focus to the editor.
Tapping the ribbon's padding or dividers also keeps the editor focused.
On desktop, select draft text to open the floating formatting toolbar. Its
compact frame uses 4px outer padding with concentric button corners, a white
light-mode background, a thin border, and a soft downward shadow. Check
Bold and the text-style dropdown in both light and dark mode.
When checking this transition, type a long draft without pressing Enter, then
shorten it and resize the pane. It should expand when the text no longer fits
beside the buttons and collapse when it fits again, without flickering between
layouts. Also add and remove a line break or attachment and
confirm the draft and caret position survive. The attachment and send controls
should remain usable in both layouts. Existing message and reply edit inputs show
Add, Discard Edit, and Send on phones; desktop keeps Attach files in place of Add.
Escape also cancels an edit. The iOS app uses its native media picker. Check inline and unified edits
on desktop and touch: attach a file and save, then edit again and discard changes
without changing the original message or attachments.
The iOS share sheet keeps its editor above the attachment and formatting controls.
Check this arrangement at both phone and tablet widths. Its To field is the
New direct message field (see [Create a channel](#create-a-channel)): people,
or one channel or group chat, which fills the field until its chip is removed.
Send posts into that channel and closes the sheet without leaving the current
view. Phones and tablets behave the same.

With a wrapping draft present, repeatedly narrow and widen the desktop split
and window, then scroll the message history. The composer should settle into
the matching layout without `ResizeObserver loop completed with undelivered
notifications` errors. Resize-triggered wrapping measurements run in the next
animation frame; draft edits still measure before their first paint.

On Android, tap `@` on the software keyboard in an empty channel composer or
after a space: the mentions menu should open above the keyboard. Type a name to
filter, then tap a result to insert one mention without sending the draft.
An `@` inside a word stays literal text. Check hardware-keyboard input too;
it should open only one menu.
The same software-keyboard check applies to `:` for emoji and `/` for formatting
commands: type a search and tap a result without sending the draft.
After picking a person, keep typing right after the chip and after a space,
take a suggestion, Backspace into the chip and hold Backspace: no text is
typed twice, the chip goes in one Backspace, and the caret stays put. Check
with a keyboard that composes words (Gboard on a phone; on the emulator Gboard
commits each key, so also try an AOSP keyboard).
Type `/gif` or choose **GIF** from `+`. The rounded picker replaces any active
formatting or link menu, opens above the composer on phones, and stays visible
after you choose the action, including with the iOS keyboard open. Both the `/`
formatting menu and the GIF picker span the available chat width on phones,
using the mentions menu's side gutters.
If the browser has no caret selection or its range has no rendered geometry,
the GIF picker anchors to its editor rather than staying hidden.
The larger desktop GIF picker stays within the viewport on narrow screens.
Repeat after scrolling the page: the picker must stay beside the composer,
without adding the page's scroll offset to its fixed position.
Open and dismiss the keyboard while the picker is open: it must recalculate
its placement and available height. Focusing search must not scroll the page
away from the composer.
Trending GIFs show first, with the large search field focused on both desktop
and phones. Search keeps the composer expanded, and tapping anywhere in the
search field keeps focus there. Tap a GIF to download its original animated bytes
and upload them to Macro's static-file service before insertion, without sending
the draft. The picker shows upload progress and prevents duplicate selections;
a failure removes the unused upload and leaves the picker open for retry. Closing
the picker, changing the draft, or losing edit permission prevents a late insertion.
Cancellation aborts the transfer and discards any completed upload that was not inserted.
On desktop, arrow keys move through the two-column grid and scroll the full
selection outline into view; Enter inserts it and Escape closes the picker.
Check that GIFs animate in the picker, in the draft, after sending, after copying
and pasting, and in the enlarged image viewer. Newly inserted GIFs use static-file references; picker
previews and existing Klipy URL images still load directly with anonymous CORS.

Closed mention menus do not gather, rank, or paginate candidates. When checking
channel-switch performance, include touch navigation back to the list and reopening
a cached channel without typing `@`. Then open mentions, search, close, and reopen:
results must reflect current people and entities, and scrolling or keyboard
navigation must still load more results. Check both mobile and desktop.

In a task, project, or document Discussion the `@` menu's people come from the
contact directory. Until they arrive, People shows Macro (when it matches) and
loading rows where the people and other agents will go, and a phone lists
nothing below Macro yet. On desktop, Booking Links are a section below People,
so their late answer never pushes People's rows down; phones pin People rows
above the rest of their single list.
On a fresh load and on reopening, at desktop and phone width, no agent may show
in a row a person then takes, and the menu must not change height as they land.
The loading rows stay blank for the first half second, so an ordinary open
shows no loading state. When the local cache has not answered within two
seconds (a busy cache, or one changing owner across tabs), People lists the
server's people instead and keeps them in place for that query.
When the people read fails, the menu reads it again once by itself and shows
"Couldn't load people" with Retry if that fails too, or if nothing has answered
by the time the rows stop waiting. People never disappears without a message.

In a channel or DM the `@` menu's People offers the conversation's
participants only: nobody else can be mentioned there. Until they load,
People waits with loading rows as above instead of listing no one, and a
failed read shows "Couldn't load people" with Retry. A typed name no
participant has shows "Only participants can be mentioned here" under
People, rather than an empty People beside, say, that person's DM under
Channels. To check, type the name of a teammate who is not in a channel you
are in, on desktop and at phone width. The channels end-to-end suite covers
this as CMP-17 (desktop), CMP-18 (phone) and CMP-19 (members still loading).

The shared `@` menu also offers `Recent agent sessions` after Channels and
before Companies (the latest 500 accessible sessions, searchable by title or
persona). These inline chips show the shared
agent icon and an underlined session name, and open the existing session when clicked.
They are references, not bot invocations: selecting a session does not start a new
agent run. Sending or editing a message that references a session you own grants
that channel/DM edit access to it. Non-owner references do not create grants.
Access follows active membership; deleting the reference does not revoke the
grant. Inaccessible sessions render a private/deleted label. Chips omit persona
avatars and status; previews refresh periodically while the browser tab is active
to update titles and access.

Placeholder `Type @ to share with #<name>`. Click it, `type_text`, press Enter to send.
On touch devices, Send activates on release, not when pressed down. Holding or
cancelling a press does not send; releasing outside the button keeps the draft.
The composer keeps keyboard focus when sending. New local messages lift into place
with a gentle settle on touch devices; history stays still and Reduce Motion
disables the entrance animation.
The message renders immediately with avatar, email, timestamp. Composer extras: `Attach
files` and the `Send message` button. Replies also include a close-reply control.

Hover a message for its action menu. `Reply` on a top-level message opens that thread. On
an existing thread reply, it inserts a one-line reply-target reference into the composer;
clicking the reference navigates back to that reply. References to the current
channel navigate in place, including inside the preview panel, without opening
another split. If text in the message is
browser-selected before `Reply` is clicked, the reference previews only the selected text.
Clicking `Reply` again for a message already referenced anywhere in the draft keeps
the existing reference and draft unchanged, even if a different text selection is used.
For agent-session messages, the reference previews the resolved answer or current activity
rather than the internal Magic Chip marker.
Agent-session announcements use the same ReplyTarget reference for the prompting channel
message; ordinary Markdown blockquotes remain presentation-only and do not count as replies.
The composer always keeps an editable empty line after a block reference, including after
the user deletes that line, so clicking below the reference can restore the text caret.

The mention menu offers a single `@Macro`, which opens an agent session. The classic
in-channel bot, which the menu no longer offers, answers in the thread. Its tool calls execute immediately — there is
no composer or pending-confirmation card in a channel, so asking it to create a calendar
event without attendees creates the event right away (unlike an agent session, where
creation waits for the session owner to review it). For an event with attendees the bot is prompted to
ask for confirmation in the thread first, since Google sends the invitations the moment the
event is created — no invitation goes out from the initial request. It cannot draft or send
email at all. A bot or agent reply posted for a person shares, as that person, the linked items
(chips, attachments, or forms presented as cards in the reply's steps) that the replying bot created for them while answering: those with a
`created` activity row by that bot on the person's behalf since the person's latest message in
the thread before the reply, or, for a bot message that starts its own thread (a poll card
posted top-level), their latest message in the channel. Forms and databases an agent creates
through code mode (its SDK token) are attributed to its bot like native tool creations. Activity arrives asynchronously, so missing rows are re-checked
after 5 and 30 seconds. Existing items it links, plain URLs, and bot posts with no person
behind them share nothing. The bot never asks whether to share; it calls `ShareWithChannel` when asked to
share an existing item. Private and confidential calendar events stay unshared, and a
calendar event can only be shared by someone who holds it on their own calendar.
The bot's prompt carries the current date and time in the mentioning user's
own time zone (the default time zone they set, else their primary
calendar's; see `calendar_events`' `CalendarOccurrenceService::time_zone`), so it resolves relative times ("tomorrow at 4",
"EOD") without asking; when neither names a zone the prompt falls back to UTC and the
bot asks before scheduling a specific clock time. Within the rollout, `@Macro` — plus
`@cursor` / `@codex` when available — opens
an agent session; follow-up
`@` mentions of that bot in the same thread route to it.
An agent mentioned in a thread reply gets, on its first turn, the images and
videos on the mentioning message and then on the thread root and earlier
replies (at most 8, no duplicates); follow-ups carry only their own files.
Files elsewhere in the channel appear only as `<attachment>` entries in its
context. To check, post an image on a thread root, mention an agent in a
reply without attaching anything, and confirm it describes the image.
Macro Coding Agent (`@coder`) is unavailable in mention suggestions, including
when it appears among existing participants or bots. Check with the agents
rollout both enabled and disabled.

Agent-authored messages trigger other agents exactly like a person's: an explicit
mention starts or continues the mentioned agent's session, and an unmentioned reply
in a thread can reach another live agent there by quote-reply or inference. The
originating user's permissions, connected runtime, and usage allowance apply through
the bot message's server-recorded attribution. Autonomous webhook posts without that
attribution trigger nothing, and a bot never triggers its own session. Finalized bot
answers are evaluated like new posts, mentioned or not; streaming updates and
ordinary edits are not. Agents handing the thread back and forth stop after 128
agent turns (64 round trips) with no person writing in between; the next agent
message is logged and triggers nothing, before any classifier runs. The invoked session's
prompt reads "Started by <agent> for <person>" (or "Asked by" on a follow-up).
To verify, ask session-backed `@Macro` to post a mention of `@cursor`, then have
Cursor post a mention of session-backed Macro in the same thread. Check that the
first mention opens Cursor and the return mention continues Macro's existing
session. Repeat with revoked channel access and confirm no new work starts.

When the backend is configured with AI usage enforcement, a rejected classic
`@Macro` request gets a thread reply explaining the allowance failure (for example,
`ai_allowance_exhausted`) or temporary validation failure (`ai_billing_unavailable`),
without a lingering thinking placeholder. This also applies in document discussions.
Optional unmentioned follow-up inference, including attached-image descriptions,
is skipped when admission fails; silence does not mean the request was approved.
Explicit mentions and reply-target routing still reach downstream execution checks.
To verify after backend wiring, test an exhausted account and unavailable billing:
explicit classic mentions should show the failure, while unmentioned follow-ups
should not generate responses. Repeat with an attached image. Enforcement is off
by default; browser verification requires a configured backend.

A follow-up sent while that session is still working stops the current turn,
posts a new Magic Chip on the follow-up message, and steers the agent with
that text — the chip appears at the follow-up, not after the cancelled turn
finishes.
The reply renders a Magic Chip: a fixed 88px two-row card on desktop and mobile,
including lazy loading. The header shows a leading status icon, agent name, model
(hidden below 600px), an xs status badge, and an outlined **Open session** button
(icon-only and circular on narrow cards). Working and tool calls use a slow Morph;
lazy loading and queued states use a gray pulsing dot. Done uses a filled check circle,
errors a warning circle, input requests a yellow question circle, and stopped a square.
The lower row shows either a full-width PR preview with available line diff counts or
one truncated line of agent output. Failure explanations replace that preview; tool
commands and other secondary details stay inside the session. There are no tooltips.
Click the card or **Open session** to read the full response or answer a question;
click the PR to open its Macro split (GitHub until its entity has synced). While the
synced PR is open, not a draft, and every check on its head commit has finished
with a success, skipped, or neutral conclusion, a green **Merge** button sits at
the end of the PR row. It asks
**Merge pull request?** first, showing the title and repository/PR number in the
shared confirmation dialog (a bottom drawer on phones). **Cancel** returns to the
chip; **Merge pull request** merges on GitHub with your own linked GitHub account,
so GitHub's permissions and branch protections apply; a refusal shows
GitHub's reason as a toast, and success flips the chip to merged without a reload.
Draft PRs, PRs with no checks, and PRs whose checks are still running or failing
show no Merge button. Merged and closed PRs show no Merge button. Expanded session mentions retain their
collapse control. The card never expands in place.

Built-in provider agents are offered before account setup, each within its own
rollout: `@cursor` requires the `enable-cursor-agents` flag, and `@codex`
requires `enable-codex-agents` (locally, both in the stack's flagPig
dashboard). Outside a rollout the entry is absent from
the mention menu and from task agent assignees, even when that bot is already a
channel participant. Custom agents keep their channel visibility rules
regardless of which harness they use.
A mention without a connected account creates no session and replies in the thread
with a **Connect Cursor** or **Connect Codex** chip. Each chip
opens Settings → Agents → Machines, where the connection cards in the reader's rollout are visible. The same
chip reads **connected** after setup; mention the bot again to start a session.
Codex also prompts for a cloud environment when ChatGPT is connected but no
environment has been saved. New sessions use that environment on
`main`; there is no automatic repository selection. Follow-up mentions continue the same agent session. When
the provider URL arrives, the session header offers **Open in Codex**. Codex
assistant text appears as complete messages while tool activity and thinking
can continue updating during the turn. Mention
eligibility is covered by component/query tests; the channel interaction requires
a configured backend for end-to-end verification.

Within the Cursor rollout, `@cursor` is offered whether connected or not. A mention from someone with
no Cursor API key opens no session: the Cursor bot replies in the thread that
`@cursor` runs on their own account and is not connected yet, followed by a
**Connect Cursor** chip. Clicking the chip opens Settings → Agents → Machines; once a key
is saved the same chip reads **Cursor connected** and stops navigating. The
original mention is not replayed - mention `@cursor` again after connecting.

Cursor sessions choose a repository from the mentioning user's linked GitHub App
installations on their first prompt. A session without a repository can still use
Macro and connected MCP tools, but cannot use the Git proxy. For a PR smoke test,
link the GitHub account and App installation in the same environment first, then
name the repository explicitly in a new session's prompt.

PR status in an open Magic Chip updates from connection-gateway events after
webhook sync. Reconnecting refreshes active PR lookups to recover missed updates.
A late webhook does not require reloading the page.

When the agent requests permission or input, the Magic Chip displays the waiting
status for its anchored turn. Open the session to answer; editors and owners can
respond there. The chip follows the agent's next activity after the answer.
A tool call explicitly acting as the session owner in a turn somebody else
prompted, held for that owner’s approval reads `Waiting for approval`; only the owner approves it, in the session.

Coding agents use `macro_internal.set_pull_request` to register an existing or
new GitHub PR with their session. Macro Internal MCP is hosted by the harness
service at `/mcp/internal` on its egress listener, separately from workspace MCP.
Cursor, sandbox, and macrod sessions receive session-scoped credentials; the
model supplies only the URL. The tool records the link, not the GitHub PR itself,
and returns the session's `/app/agent/<id>` URL. When the session has a task, the
PR is linked to it. A minute later, if neither the session owner nor their teams
have the PR's record by then, Macro fetches the PR through the GitHub App
installation on its repository and stores the same record a webhook would, for
each of that installation's sources that has none, when the session owner or one
of their teams made that installation. The task's PR chip and its side panel then open the
PR in Macro even when GitHub sends no webhook for it.
Macro Internal MCP's server instructions ask coding agents to register PRs with
it, to link the returned session URL in the PR description (the PR block reads
that link as the PR's origin), to open them ready for review rather than as
drafts, and to get CI passing before handing off. External MCP clients get the
ready-for-review rule in Macro's MCP instructions, and in-app agents tell coding
agents they dispatch. It is not prepended
to individual user messages. Cursor
enables automatic PR creation when a repository is selected. Its returned URL
is also recorded because
automatic creation can finish after the agent stops. Repeated registration is
idempotent. The PR URL is stored on the session row, independently of conversation
history. Registration sends a session-update gateway notification so mounted
chips reload the current link; reconnecting also refreshes it. Multiple chips
for the same session share its metadata, and loading it leaves the surrounding
editor visible.

When Cursor or Codex reports a pull request, the chip header shows its GitHub
link. Codex links can arrive after the assistant finishes; a session-update event
refreshes mounted chips without a new conversation message. Codex checks provider
PR metadata every 20 seconds while attached. Viewing a disconnected Codex session
reads saved history; sending a message reattaches the runtime. Refresh requires its original
ChatGPT connection to remain connected. The link remains
usable while the webhook mapping is loading or absent, then becomes a Macro PR
entity link once synced. On narrow chips, long PR names truncate with an
ellipsis; hover the link to inspect the full title. Codex delayed-link discovery,
duplicate and changed metadata updates, and opening the exact PR URL were verified
in Chromium with mocked session snapshots and realtime invalidation. This UI check
does not prove live provider discovery; backend tests separately cover delayed
provider metadata.

When an agent links its session to a task with `macro_internal.link_task`, the
session header (and the side panel's **Task** row) shows a task chip before the
PR chip: the task title, or `Task` while loading or without access. Clicking it
opens the task in a new split (in place on touch devices). Linking a different
task sends the same session-update notification, so mounted headers refresh.
When the agent names that task in a reply — after creating or linking it, or
later — the reply includes an `<m-document-mention>` task chip, not a URL or
`MACRO-` id.

When the agent stops to ask a question the question takes the area in the passage's
place, cropped and expandable the same way: the prompt, then what is asked - a form's
fields (choice rows with an accent box, an `Other` row when the agent allows a free-text
answer, text and number inputs, a yes/no), a URL request's host and address, or a Macro
user tool's draft (`SendEmail`, `CreateCalendarEvent`) in the tool's own composer - the
same email compose or calendar event form the session shows, editable in place; expand
the area to reach its `Send`/`Create`, which answers with the edited draft. A row at the
bottom of the area carries the other decisions, refusal first: `Dismiss · Open in session`
for a tool draft, `Decline · Submit · Open in session` (or `Open` for a URL) for a question.
Only the session's owner can act; other viewers see the question read-only and the header
names who is being waited on. Once answered, the area shows the agent's passage again.
A prompt the agent read out of a channel or document thread opens no review card at all:
the reply writes the whole email or calendar event into the thread and asks whether to go
ahead, and a reply in that same thread approving it ("yes, send it" / "go ahead") is the
confirmation - the agent then sends or creates directly (`SendConfirmedEmail` and
`CreateConfirmedCalendarEvent`, or in code mode `macro.email.sendConfirmed`,
`EmailMessage.forwardConfirmed`, `EmailDraft.send` and `macro.calendar.createConfirmed`),
with no session visit needed. Being asked to send or
schedule something only produces the draft; nothing goes out before that approving reply.
Images made with `GenerateImage` are saved to static file service. The bot embeds
the returned URL as a Markdown image in its channel reply; generated images have
no document mention or filename card.
Agent replies may contain mention chips (`<m-document-mention>`) that render like any
other channel mention. A mention of an image document (PNG, JPG, GIF, SVG, WebP)
also unfurls beneath the message text as an image card: a header with the filename
above the picture,
inside the message's `[data-message-mentioned-images]` element. The chip stays;
clicking the card opens the image document in a split. The same image mentioned
twice unfurls once, mentions of other document types, channels, and chats never
unfurl, and an inaccessible image shows no card (a mention that names an
image file type holds its card until the preview says so, then drops it). This applies to every channel
message, not only bot replies, so a person sharing an image document by `@`
mention sees the same card. The preview shows `Preparing preview` until storage
has the bytes. Document mentions and preview cards load
in bounded batches, including task status/priority/assignees and the viewer's edit
permission. Task badges can appear with the initial preview rather than waiting for
separate properties/document-metadata requests; cached titles may appear first while
those edges load. Ordinary document/task mentions do not wait for the built-in skills
list. Built-in skill mentions retain their non-document behavior.
The Magic Chip that streams the agent's reply stays inside the message column: long
thoughts, file paths, and unbreakable tokens wrap or truncate instead of expanding the
thread past the chat's right edge.

## Find in a channel

`Cmd+F` in a channel (its message list or composer) opens the find bar at the
top right of the messages. **Find in channel** in the channel's menu opens it
too: the title menu's `...` dropdown on desktop, the title sheet on touch
(tap the name), and the channel block's file menu. From another tab it
switches to Messages first (`useChannelFind`, `ChannelSurface`). On touch the
menu is the only way in: touch attaches no hotkeys (`useHotKeyRoot`), even
with a hardware keyboard. Its field is the Search field's editor
(`ChannelFindField` over `SearchbarInput`, `variant="inline"`), read in a
channel scope (`CHANNEL_FIND_SCOPE`): `from:` reads as it does in the
Search view, so `from:me`, `from:<address>` and `from:<name>` are drawn as
operators, and every other operator (`tag:`, `status:`, `type:doc`, `in:#`)
is a word, drawn and searched as plain text, as Mail's operators are. The
only rows offered are `from:`, `me` and the channel's other members (`people`
on `SearchbarInput`, `channelMembersTyped`: a word of each name, or the
address, starting with what is typed, at most eight), and `From <member>` for
a word of three letters or more that starts a member's name. Enter on an active row writes it; otherwise Enter submits, then steps to
the next match (Shift+Enter the previous one), the arrows step when no row is
shown, and Escape hides the rows first and then closes the bar. Only a new
search's first results and those steps move the list to a match and flash it:
results that change under the same search (another page, a refetch, the same
matches derived again when a live update changes the channel directory, or no
results for a moment) keep the current match, found again by message id (or
the one now at its place once it leaves the list), without scrolling
(`createFindBarController`). At the last loaded match, Enter waits for the
next page and advances once; repeated Enter presses while it loads do not
skip matches. Both directions wrap only once all pages are loaded. Changing
the search, stepping backward, or closing the bar cancels a waiting advance.
Closing it
(Escape, its close button, `Cmd+F` again) gives the focus back to what had it
when the bar opened, or to where the person was when they last went back into
the field (`Cmd+F`, a click or a tap). An editor takes it back through its
own focus, keeping its caret (`createFindBarController`). When nothing had it,
as when the channel's menu opens the bar, or that element is gone or hidden,
the message list takes it.

The request (`readChannelFindQuery`) sends `from:` people as
`/search/channel`'s `sender_ids` (`me` is the viewer) and the remaining words
as its query, so only the words are highlighted; a sender alone (`from:me`,
or a person picked from the rows) lists their messages in the channel, in the
find bar's thread order (`ChannelSortTimestamp.thread`: newest thread first,
a thread's matches together). `OR` joins two people; two `from:` naming
different people match nothing. A name (`from:tod`) names the people the
Search view's rule names (`useNamedPeople`, the contacts named-by read, asked
on Enter with no debounce) and the members a word of whose name starts with
each typed word, since the read stops at its first 20 people; the channel
search keeps their messages in this channel, former members' included. While
the read answers, the bar shows it is searching and sends nothing; a name
naming no one matches nothing.

## Message scrolling and navigation

Thread rails end at the last reply avatar when there is no inline composer or
footer below it, including when the parent message was deleted. Grouped replies
after that avatar do not extend the rail. On mobile (or with the unified
composer), starting a first reply adds no rail to the parent; replying to an
existing thread keeps its reply branches without a dangling composer segment.
Desktop inline replies still connect to their composer.

Channels open at the latest message, with short conversations aligned above the
composer. Incoming messages and growing replies stay in view while the channel is
at the bottom. Consecutive sends stay pinned through server acknowledgement and
composer resizing, without bouncing upward between messages.
Scrolling up more than 1px leaves the viewport on the history being read, even
when only slightly above the bottom. Composer and viewport resizing respect the
same boundary. Returning to the bottom resumes following; loading older messages
preserves the reading position.

On Safari and iOS, open or navigate near the oldest loaded messages and allow the
history buffer to fill, then flick into older history. Loading should stop once
roughly six screens are available above the viewport and resume as you approach
that buffer. Check that pagination retains the visible message, and that latest
stays pinned when messages arrive, images load, or the composer resizes. Verify
message/reply navigation, restoration, and the custom scrollbar after pagination.
Very long flings or slow responses can still exhaust the available scroll range.
In the iOS app, fling repeatedly through a long channel, starting each fling before
the previous one's momentum ends, then let it settle. The messages must not jump when
scrolling comes to rest, nor when it bounces or is held against the top of loaded history.
In a channel opened for the first time, fling up through unmeasured history and
straight back down: scrolling must stop at the latest message, never in blank space
below it.

Inline document mentions should show their stored title before entering the viewport
and while preview requests are pending. With a slow preview response, check that a
long, unchanged title retains its line wrapping as the preview loads; a renamed
document should update to its fetched title afterward.

Message and reply links reveal the target inside its thread. Keyboard message
navigation scrolls only when the selected message is outside the usable viewport.
With a message selected, `E` edits your own message and does nothing on someone
else's message. Check both root messages and thread replies from a Home split:
an incoming selection must not mark the Home item done or edit the thread root.
Press `Escape` to clear selection; the parent Home shortcut is then available
again. Typing `e` in the composer or inline editor should still enter text.
Verify a message link in a fresh browser tab as well as inside an open channel:
the initial page should center the requested message, including older history.
On a cold notification open, the destination shows the three-block Macro loader
while channel metadata and the targeted message window load in parallel. It
must not briefly fetch or display the latest messages before resolving an
uncached message link. Explicit thread replies load their parent window and
replies together; known root messages skip the message-kind lookup. Throttle
these requests and verify the loader transitions directly to the target,
without a blank body or message-shaped placeholders. A newer link supersedes an
unresolved one, while a jump inside an already-mounted conversation preserves its composer.
Returning through split navigation restores the saved message position and expanded
threads. Switching channel tabs and returning restores the Messages position,
expanded threads, and pending reply from when the tab was left. The `Scroll to bottom` control appears when scrolling down through history;
it returns to the latest page even after opening a link into old history.
On touch devices a round **Jump to latest** button sits bottom-right above the
composer whenever the list is away from the bottom, in either scroll direction;
tapping it smooth-scrolls to latest and keeps the keyboard open.
The jump waits for that page to reach the rendered list.
While a phone prompt such as **Update your time zone?** shows above the
composer, the list ends above the prompt and the button sits above it, so the
latest message scrolls clear of the prompt and both take a tap. When the
virtual keyboard is open and covers the prompt, both sit just above the
composer instead.
A newer message navigation cancels a pending jump to latest. Scrolling manually
or choosing another destination also cancels the initial target's delayed fallback.
A touch tap leaves pending navigation intact; a vertical finger drag cancels it.

The **Unread notification** chip navigates unread threads whose destinations are
outside the viewport. A collapsed thread with hidden unread replies shows a
dot and accent border on its show-replies control. While that control is visible,
those hidden replies do not contribute to the floating chip; scrolling it out of
view restores the chip, pointing toward the control. Expanded threads use actual
unread message positions. A visible unread reply does not hide other offscreen
unread replies in the same thread.
There is one chip, targeting the most recently active eligible unread thread.
Its count includes only distinct offscreen unread threads, not notifications.
Three replies and a mention in one thread count as one; reactions do not count.
Clicking the chip expands the target thread and reveals an unread message.
Scrolling an inline indicator into view does not expand the thread or mark its
hidden replies seen. Automatic read marking waits until the actual message intersects
the visible scroll area, excluding floating header/composer insets. Offscreen
overscan, collapsed replies, hidden panes, and background tabs remain unread.
Expanded standalone threads and the thread side panel use the same visibility
rule. New notifications on an already-mounted offscreen reply remain unread until
that reply comes into view. Explicit notification clicks and mark-read actions
retain their existing behavior.

Visibility is conservative: moving a partly off-window pane without crossing
either observer's visibility threshold can leave a now-visible reply unread
until the next intersection update or an explicit mark-read action.

Check the last channel message with a long collapsed unread thread: at the bottom,
the inline dot and accent border should be visible without a downward chip. With
another unread thread above, an upward chip should remain and count only that offscreen thread.
Scroll the disclosure out of view and back, expand and manually collapse the
thread, and check composer/mobile insets. The indicator must appear even before
full reply data loads. Check a target below the viewport, an unloaded parent, live
notifications, and switching channels while notifications load. Loading this
channel's notification edge must not delay its messages or activate the global
GraphQL notification feed.

On native iOS, tapping a thread reply push in Notification Center or on the lock
screen should open its channel, expand the parent thread, and reveal the actual
reply. Verify with the app backgrounded and after terminating it. Use an older
thread with a reply hidden by the collapsed preview so opening only the channel
or parent message cannot satisfy the check. See the
[native notification regression procedure](../../apps/web/tests/native/ios/README.md#thread-reply-push-notifications)
for simulator setup.

The `[data-channel-scroll]` element is the scroll surface. Its virtualized rows are
keyed by message ID; offscreen rows are normally absent from the DOM.

On a cold channel open, verify that delayed bot/agent mention requests leave the
messages and composer visible. Expand a thread while its replies are still
loading: existing preview replies should remain visible until the full list
arrives. Repeat after reopening the channel to cover both cold and cached data.
For PR mentions, also fail a GitHub connection-status request, scroll through
virtualized rows repeatedly, and verify remounts make no new status requests.
An explicit retry or completed OAuth must still refresh the status, even if all
mentions have unmounted or only disabled preview observers remain. Then paste a
mention while the retry is held pending. The composer must stay visible and
focused, and messages containing PR mentions must render immediately. Resolve
the retry as linked, unlinked, or failed: none should hide the surrounding UI;
only a confirmed unlinked/reauthentication status changes the chip to a link.
After a confirmed unlinked status, fail a refetch and remount the mention: it
must remain a plain GitHub link without hiding the surrounding UI.
Scrolling a collapsed thread into view must keep its timeline preview unchanged,
without fetching or revealing the full reply list. Cached replies from a previous
expansion must not enlarge that preview either. Explicit expansion, replying,
and message/unread-chip navigation may still open the thread.

Channel messages, thread replies, reactions, edits, deletions, and typing go
through the shared message API at `GET|POST /dss/messages/channel/<id>` and its
`items`, `threads`, and `typing` subroutes; the `/dss/channels/<id>/message*`,
reaction, and typing routes no longer exist. Live updates arrive as one
`message_update` websocket payload per committed change (`posted`, `edited`,
`message_deleted`, `reaction_changed`, `thread_updated`, `typing`); the older
`comms_message`, `comms_reaction`, `comms_attachment`, and `comms_typing`
frames are no longer sent. Documents share the same client, cache, and
components (see documents.md).

Reopening a cached channel, reconnecting its live subscription, or returning
from an absence past the presence window revalidates its timeline with
`GET /dss/messages/channel/<id>/timeline?selection=<default latest-page selection>`.
This replaces stale roots and their reply previews, reactions, and edits, and
removes deleted roots even when no newer top-level message exists. Loaded older
pages are also refetched using the refreshed cursors. A committed live change
restarts any in-flight channel timeline refresh, including when older pages are
still loading, so its result cannot overwrite that change. Idle channels still
apply live events without fetching; cached content stays visible if a refresh
fails. Message links still load around the targeted message.
The `channel_messages_load` event records `path: full` and `reason`
(`revalidate`, `no_cache`, `cache_not_at_latest`, or `load_around`).
Actual in-flight restarts emit a `channel.timeline_restart` span, searchable by
`channel.id`. `query.count` records the number of restarted queries;
`query.fetch_more_directions` and `query.outcomes` are arrays in the same query
order (`refetch`/`forward`/`backward` and `fulfilled`/`rejected`). The span also
records fulfilled/rejected counts and is marked as an error if any restart fails.
Idle channels emit no restart span. Request error text and message content are
not included.

To verify recovery, open a root with no replies, disconnect that client's live
updates, then add replies and reactions, edit another root, and delete a root
from a second client without posting a new top-level message. Reconnect the first
client: the collapsed preview, reply count, reactions, text, and deleted row must
all catch up without a reload. Repeat with older pages loaded and after a mobile
background/foreground cycle.

## Message reaction notifications

Message reaction notifications are enabled by default. The message author can
turn them off with **Message reactions** in notification settings. Adding a
reaction from another account notifies the author; self-reactions and removing a
reaction do not notify.

In Home, reactions belong to the message's thread row: a top-level message uses
its own row, and a reply uses its parent thread. Verify that an incoming reaction
brings that row back into the inbox and opens the reacted-to message.

Every surface lays a reaction out like Slack's Activity item: who reacted, then
**Reacted 👍 to:** and the message, then where (`#channel`, a group chat's
name, nothing for a DM). Check it on the inbox card (several reactions to one
message stack as one card naming everyone and every emoji), the touch Home
card, a desktop notification, and the push and email digest, which take it
from `ChannelMessageReactionMetadata`'s title and body. The push and desktop
notification cut the message at 80 characters so the channel line stays in
view. Marking the row done should clear its reaction
notifications along with the other notifications for that thread.

## Marking notifications done in the channel gutter

Desktop only, behind `enable-channel-notification-gutter` (locally, set in the
stack's flagPig dashboard).
Open a channel in a pane at least 1400px wide, so the list docks in the
gutter, with unread notifications from another account: new top-level
messages, a thread reply, and a mention. Then narrow the pane to see the
popover and the hidden states. Check that:

- A toggle with the notifications bell and a count sits at the top left of
  the gutter. With ≥240px of gutter (pane ≥1400px), it opens the list as a
  card docked in the gutter. Narrower panes open the list as a popover. There
  are no checks beside the messages and no view switch: the list, headed
  **Unread**, holds what was unread when the channel opened. Opening the
  channel from its Home or inbox row (which marks that row read) still lists
  the row's notifications, without their unread dot.
- Scrolling through every message leaves the list unchanged; read entries
  lose their unread dot, and the toggle loses its dot once none is unread.
- A thread reply or a mention that arrives while the channel is open joins
  the list (its thread's entry, or a new one). A new top-level message does
  not; it is listed the next time the channel opens.
- Clicking an entry scrolls to its message and leaves it listed (a popover
  closes). Its check removes only that entry and marks its whole stack done:
  Home and the inbox drop it. A failed mark puts the entry back and says so.
- After the last entry is checked off (or **Mark all done**), the bell and
  the list hide; a reply or mention arriving brings the bell back. Leaving
  and reopening the channel takes a fresh list.
- While the channel's notifications load nothing shows; if the read fails,
  the bell offers Retry. Below 72px of gutter, the toggle hides.

## Requests to join

Opening a private or team channel you are not in shows **You don't have access
to this channel**, the signed-in email, and **Ask to join**. Public channels are
open to everyone, and direct messages offer no request. Sending shows **Request
sent** with **Withdraw request**. After withdrawing, asking again waits a
minute; after a denial it waits 24 hours, and the panel shows when.

The request appears in the channel timeline as "<name> (<account email>) asked
to join the channel" with **Approve** and **Deny** for any participant. The name
and full account email wrap at phone widths so reviewers can identify the
requester before answering. If the display name already is the email, it appears
only once. Every participant
also gets a **Requests to join** notification (turn it off under notification
settings) that opens the channel and marks it unread. The first answer wins and
the other participants' notifications are marked done. An approved row drops its
buttons and shows no answer: approval adds the requester, who gets the usual
"added you" invite notification, and the timeline shows the usual added row. A
denied row shows **Denied by** for everyone, and a withdrawn request shows
**Request withdrawn**. A requester waiting on
the denied view is taken into the channel when the approval arrives.

Verify with two accounts: ask from a non-member, approve or deny from a member
in another tab, and check the row, the requester's view, and the member's inbox
update without reloading. Check the panel, full requester email, and the row's
buttons at phone width.
Use a copied `/app/channels/<id>` link for a private channel absent from the
requester's channel list. The Chat workspace must offer **Ask to join** there
and open the conversation after approval. A transient loading failure still
offers **Retry** rather than an access request.

Returning to a denied channel waits for that screen's fresh request read, even
when an earlier request is cached or the read is paused offline. A missing
channel shows **Conversation unavailable** with **Retry**, without cached request
controls. Other request-read failures show an inline error and **Retry**. Retry
and background metadata refreshes keep the current unavailable or denied screen
in place until the result arrives.

## Chat navigation rail

With no conversation open, the desktop **Select a conversation** pane shows the Chat `TutorialPill` (from `features/video-tutorials`) once that video is in its catalog; touch devices show no tutorials. Enter on it plays or dismisses the tutorial instead of acting on the sidebar's highlighted row (a section heading toggles on Enter); any other button or link outside the sidebar's rows (the conversation header's **Call**, **Search conversations**, the create menu) also does what a click does, and the arrow keys bring the keyboard back into the sidebar (the list controller's `element` option).

Following a channel mention or browser notification for the conversation already
shown in Chat activates that workspace and jumps to the targeted message or reply.
It keeps the shared channel detail mounted and does not show a **Content already open**
toast. The same applies to a channel preview in Home; a closed channel opens normally.
In Chat, the detail uses the shared channel top bar with Messages, Attachments,
Participants, and Calls tabs (when calls are enabled). A message target switches
back to Messages; changing unread notifications does not restart navigation.
With the keyboard on the conversation (the message list, after Esc leaves the
composer), Tab, Shift+Tab and the number keys move along those tabs; in the
composer Tab stays the composer's, and in a split beside a list (Home, New
Home) the list's own tabs keep its keys. In the Calls tab, Enter on a focused
button beside the call rows (the channel's actions menu, **Ask Macro**,
**Invite**, **Call**) or on **Load more** does what a click does instead of
opening the highlighted call (the list controller's `element` option).

On desktop, switching conversations selects and mounts the cached conversation
immediately. Messages load alongside the notification refresh. Explicit message
or search targets apply immediately; ordinary opens start at the bottom. Notification
results never change the destination. With a slow connection, switch channels
quickly: an earlier
response must not switch back or mark that earlier channel read.

A transient notification-fetch failure keeps the conversation and composer mounted
while notifications are unavailable. So does a server fault (a GraphQL error
without an access code), which retries with backoff; without cached metadata it
shows **Conversation unavailable** with Retry, never the access-denied page. Recovery marks top-level message notifications
seen without moving the conversation. No notification read marking runs
from an abbreviated list result, even if that result is empty. Access failures (HTTP 401/403 or an access-coded error) and server-confirmed missing channels
show **Conversation unavailable** and stay hidden during retry until access is
confirmed. With GraphQL caching enabled, an empty local projection cannot hide a
server-confirmed conversation; a stale positive row cannot undo a fresh denial or
deletion. Contradictory cache membership triggers a bounded server confirmation.
An initially empty cache result waits for that confirmation before declaring the
channel unavailable. Unavailable routes still recover from invite notifications
and reconnect without mounting a message view first. A route without cached
channel metadata shows a loading skeleton in the centered message column with a
compact composer placeholder. On mobile, opening from the Recent conversation list
also navigates immediately: a slow or failed notification lookup must not prevent
messages and the composer from loading. Full-edge notification hydration runs
only after navigation is accepted; failure leaves unread state unchanged and
must not show an “Unable to open conversation” toast. A late response must not
reopen the channel or mark it read after the user leaves its mobile pane. Message
loading retains its own access/error states. Verify with the notification request
held, then failed, and with rapid back-navigation while it is pending.

The sidebar title row's **Hide navigation** control hides the whole rail.
Reopen it with **Show navigation** before the conversation title on desktop,
or as the leading header pill on touch. Chat remembers the wide-layout choice
independently of other workspaces. The rail starts at 256px on desktop and 403px
on wide touch,
docks above 720px, including in a new split. Narrow desktop panes show the
rail at full width until a conversation opens, which then fills the pane with
**Back** returning to the rail, as does pressing Chat on the app rail again;
Threads open the same way. Arrow keys and
`j`/`k` there only move along the rail; Enter opens the conversation. At 720px
or narrower, touch shows the full-frame conversation list and
full-screen navigation, with no sidebar, expand button, or reserved navigation
row. Only the safe-area top inset precedes the list. Wider touch panes use the
same touch feed as narrow touch, docked on the left with inline conversation
selection on the right. With sections disabled this is Recent with favorite pins;
with sections enabled both widths show All, DMs, and custom section
tabs with horizontally scrolling pins. Open conversations keep the
floating touch title/menu, call, and invite islands inside the preview pane;
messages scroll behind that header with the same safe-area gutter as list views.
Re-selecting the open conversation refreshes its read state and jumps to latest.

### Sidebar redesign rollout

`enable-chat-sidebar-sections` gates the desktop sidebar and touch section tabs,
not channel or direct-message creation. Deployed builds follow PostHog; locally,
set it in the stack's flagPig dashboard. Both layouts wait for the flag result. When off, desktop restores
**All**, **Recent**, and **Threads** (the latter still requires
`enable-channel-threads-preview`); phone restores its original Recent feed and
wrapping pins. Saved desktop tabs survive switching the flag on and off.
`enable-channel-tags` separately controls section management and reads.

### Live calls above the desktop sections

Both desktop sidebar layouts show **Live** below the header and above the
conversation tree, including while searching. It lists every active channel or
DM call the viewer can access, newest first, then active quick calls. A quick
call appears once rather than also as its backing channel call. Conversations
remain in their ordinary sections. With no live calls, the section is absent.

Each row shows the conversation name (or **Call with …** for a quick call) and
**Join**, or **Open** for the call already joined. Choosing an unjoined channel
or DM call opens its Call tab's waiting room without connecting; only **Join call**
there joins that exact session, even if another call starts in the channel.
Quick calls open their meeting-link setup screen. Open returns to the existing
live view without joining again. Click, Enter, and Space use the same action.
A ringing channel call has a separate **Dismiss** action that stops ringing across
devices without joining or ending the call. Its Live row remains available after
dismissal, until the call ends.

Verify with two signed-in sessions in a test-only conversation: start a call,
check that its Live row precedes the sections, open its waiting room, confirm no
connection starts until Join call, and leave all participants to check that the
row disappears without reloading. Start two calls to
check newest-first ordering, and dismiss a ring without joining. Repeat with
the sidebar flag off. At 390×844, keep the existing in-row Join/Decline and live
indicators: the standalone desktop Live section does not appear on touch.

Reopening Chat or reloading with a saved channel list displays cached conversations
while the bounded Soup pages revalidate. A settled page replaces the cached seed,
including when the page is empty. Only a cold list without cached rows shows loading
placeholders. Favorites do not add skeleton rows while channel metadata loads;
Unread-only can legitimately leave the section empty. A successfully omitted channel
favorite disappears from this rail without deleting the saved favorite, while a failed
lookup offers Retry.

### Original sidebar (flag off)

The desktop rail keeps **All** and **Recent** tabs in a shared pill track beside
New. All contains optional Favorites and independently paginated Team channels,
Channels, and DMs. Channels lists joined public and private channels. Each group
collapses and sorts independently; open groups split the available height.

`enable-channel-threads-preview` adds a **Threads** tab (locally, set in the
stack's flagPig dashboard). **All threads** clears
the channel filter, while the Conversations section lists channels and DMs with
threads the user participates in. Scrolling loads more. Selecting a conversation
filters the thread view instead of opening that conversation. On desktop, Threads
pins navigation open with no Hide navigation control. In narrow splits the thread
view fills the split like a conversation, and **Back** returns to All.

### Sectioned sidebar (flag on)

With the flag on, desktop Chat has one conversation sidebar, without All, Recent,
or Threads view tabs. The default order is Favorites, Direct messages, the
team's channels, custom sections, then **All channels**. All channels lists joined
public and private channels, including those assigned to manual or smart custom
sections. The team heading is **[Team name] channels**, with **Team channels** as
the fallback while its name is unavailable. The team section always shows joined team channels,
including channels assigned to manual or smart custom sections. Each custom
section is a top-level heading, independent of the Team channels disclosure. Empty sections
use padded, bordered cards with a short explanation, Add channels as the primary action,
and Edit section beside it. Read-only sections omit editing actions. Empty Favorites explains how to add a favorite. Private conversations
use a lock icon in the sidebar and mobile feed, including favorited private
conversations.
All section headers use the shared collapsible-section styling without leading
icons or top padding; the section stack supplies a compact 2px flex gap.
Custom-section drop zones and highlights cover both the header and its content, including the
empty state. Rejected drops show a borderless explanation; pending section data
keeps drops disabled without covering the section with a loading message.
Section, DM, and search containers use the 8px outer sidebar gutter; headings
and rows add their own item padding so headings align with the Chat title.
Rows are indented by 8px under every section, including Favorites, custom
sections, and DMs. Empty-state actions and search results avoid this extra indent. The
caret stays hidden in expanded sections until hover and remains visible when
collapsed. Shared sections show a people icon after the name; sections that
match by name also show a funnel. Separate tooltips explain sharing and the rule.
Header focus backgrounds fill the entire header row, including its
trailing controls, with no extra right padding.

The sidebar uses TanStack Virtual for the section stack, each expanded channel
list, and search results. Rows retain stable identities and measured positions
through live refreshes and section reordering; focused and dragged rows remain
mounted when they leave the visible range. Each section tracks its own measured
position, including when other sections change height without changing the total
stack height, so rows do not leave blank gaps behind. Creation and editing use
the same separate dialog without replacing the section heading.
Keyboard navigation scrolls immediately, without animation, only when the
highlighted row enters the viewport's two-row context margin, leaving neighboring
rows visible above and below. The margin shrinks in short sections.
Section jumps also reveal the heading with surrounding context.
Sections default to their natural content height and scroll together in the sidebar.
There are no vertical resize handles or per-section scroll areas by default. Saved
section heights remain stored but do not constrain the lists.

`enable-chat-sidebar-section-resize` opts into vertical resizing on desktop. It is
off by default, including development; `VITE_ENABLE_CHAT_SIDEBAR_SECTION_RESIZE`
overrides it locally. When enabled, sections scroll independently. All channels
uses the sidebar scroll area when last and without a saved height. Lists with more
than two items offer a resize grip, bounded by content and pane height. Favorites
and Direct messages default to four rows. Focus a resize grip and use Up/Down to
resize by 20px (100px with Shift), or double-click to restore the default. Heights
remain personal and survive turning the flag off and back on.

For a viewer on a team, **Direct messages** holds two collapsible groups,
**Team** then **External**, in place of one list. Team lists DMs with people on
the viewer's team roster; External lists everyone else's, people without a Macro
account included, but only once someone has written in them. Both groups list
every joined DM, not only loaded pages. A DM moves between groups when the
cached team roster refreshes after a team change. Each group keeps its own
collapse state, Sort, and Display choices (it starts from the section's), unread
count, and **Mark all as read**; a collapsed group keeps its unread rows. Its
menu mutes the group's own conversations rather than storing a section
setting, since notification settings are stored only per section. The
section's own actions still cover every DM. Empty Team shows a
"Message a teammate" hint; empty External is hidden. A viewer on no team, or
before the roster loads, sees one list as before. Group conversations stay in
**All channels**; favorited DMs also show in Favorites. Focus a group heading
and press Enter, `h`, or `l` to collapse or expand it.

Search covers channels and DMs regardless of section
placement. It lists **Not joined** channels first, then **Recent** when empty or
**Channels** for a typed query. Join uses the existing channel join action.
There is no separate Browse channels row. Closing search restores the sectioned
list. Collapsed sections retain unread rows by default; **Display → Unread when
collapsed** turns those rows off without changing expanded membership. Off-page
unread rows supplement only collapsed groups with that setting enabled; expanded
groups keep the source's page order. A collapsed section and **Unread only**
also keep a channel whose only unread is a mention in a thread: its row shows the
mention count and no unread dot, and the mention lights the Chat badge. Being
added to a channel does not make it unread; opening the channel in Chat marks
its invite seen, which tidies Notifications.

Drag a section heading or its name to reorder sections. There is no drag-handle
icon. Keyboard focus reveals an icon-free **Reorder** control over the heading
without increasing its height; use Up/Down to move the section. Pointer dragging
starts only after more than 8px of movement, never from holding still. A normal
heading click toggles the section; releasing a drag does not. Add and menu buttons
never start a drag. The drag highlight covers the section name without shifting
its text or controls.
An insertion line shows the destination. Section order is a personal
preference, including for shared sections, and survives reloads. The dragged
section appears as a card preview while its source is subdued. Other sections
animate into their new positions on drop or keyboard reorder, except with reduced
motion enabled. Dragging near the sidebar's top or bottom uses the same edge-scroll
mechanism as Gantt; wheel scrolling remains available during a drag. With vertical
resizing enabled, dragging a resize grip near the sidebar's top or bottom also
scrolls the sidebar, including while the pointer stays still. Resize drags
compensate for that movement and retain pointer capture until release or cancellation.

Section membership comes from the server's complete visible channel-ID lists.
The sidebar shows available channel rows immediately, from the channel
directory's records. Only the rows on screen in open sections (on a phone, the
selected section tab), with a few beyond each end, are looked up by ID, at most
200 at a time in at most 16 lookups: one shared by-ID query per batch of up to
25 (a sparse list's neighbouring IDs sharing one) supplies cached channel data
and fetches only missing records using Soup's generic explicit-entity
hydration. When the cache has not answered after one second of visible time
(an owner handoff, a slow start), the batch reads all of its records from the
server instead. Those rows show, also through owner handoffs, until the cache
answers; the cache's answer then replaces them whole, so the batch never shows
a mix of the two. A channel that answer has no row for leaves the batch until
the cache has read it from the server, and a row the server had newer shows the
cache's copy until the cache hears of the change. A cache that fails or cannot
be reached keeps the server's rows. A collapsed or scrolled-away section looks
up nothing; its count
comes from the 100 newest unread channels, so beyond 100 unread a count is a
lower bound. Further unread pages load only while a section on screen lists
every unread member (a collapsed section showing its unread rows, or a
favorites or custom section filtered to Unread only); the pages read stay while
a section on show lists them and are dropped once none does. While none is on
screen, notifications refresh only the first page; once one is back on screen,
each kept page that has missed updates for 30 s is read again, and a page that
read did not reach before the section left is read on its next return. A newer
unread channel pushes the last row of a page onto the next one; while a section
is on screen, that next page is read again from where the page before it now
ends, so the pushed row stays listed.
Members no record holds are looked up 25 at a time as an open section's
loading row comes on screen, ahead of the rows on screen, and after 100 that
turn out unavailable the section shows **Load more** in place of further
loading (the phone list too, under its rows or in place of its empty state);
the members found stay listed while the section is open, until a lookup no
longer returns them. Unread only sections look up no such members. With
sidebar sections off, the original rail renders open favorites whole and looks
them up within the same caps, and looks up the members of open labels only
while a row of theirs is on screen in an open team section. Channel batching and unread refreshes
stay in the channel query layer; the sidebar does not coordinate separate cache
and network queries. Reading a channel notification retains already-resolved
section members while their unread state refreshes. Only unresolved members show
loading feedback, and changing membership or accounts starts a fresh lookup.
Each expanded section appends skeleton rows while its remaining channels load,
using the same row indentation and icon/text columns as loaded channels.
A failed fetch keeps available rows and replaces that section's loading feedback
with Retry. Loading sections must not briefly show an empty-state hint.
Collapsing a section hides its loading feedback and stops looking up its
members by ID, without changing membership.
The header does not show a Loading sections/Retry strip during normal loading.
Section reads use the shared bounded retry policy, retry on focus, and preserve
cached sections during a refetch. A failed initial load retains a compact error
and Retry action. Until section metadata is available, New section explains its
unavailable state in the creation menu; ordinary conversations remain usable.

Favorites open the same channel detail as ordinary rows. A single click opens a
row even when channel data refreshes between pressing and releasing the pointer;
section and search lists retain row identity through those updates. Shift-clicking
a favorite, channel, or DM opens it in a new split. Rejected navigation and failed
hydration must not mark notifications read. Context menus retain Mark Read,
Open in new split, Unfavorite, notification controls, and Copy Link.

Favorites defaults to **Custom order**. Drag a favorite onto another favorite to
move it to that position; an accent insertion line shows the exact destination
above or below the target row. The order saves through the shared favorites API
and survives reloads. Hidden favorites and favorites of other entity types keep
their positions. **Sort → Custom order** restores dragging after choosing an
automatic sort. Releasing over a favorite preserves the drop target through
scroll updates; releasing outside the list leaves the order unchanged. Dropping
a favorite does not open its conversation or move it into a custom section.
Failed saves roll back and show an error toast.

### Sections

Sections reuse channel labels. The existing `enable-channel-tags` flag controls
section management; locally, turn it on in the stack's flagPig dashboard.
Turning the flag off hides section controls and stops label reads without
deleting saved labels. Channel and direct-message creation remain independent of
the label service and its feature flag.

Use **New → New section** to open the section dialog. **Add to section → New section**
opens the same dialog with that channel selected. Create saves the section; Cancel
or Escape discards the draft. New sections append before All channels without
re-sorting existing sections, and the sidebar reveals the new heading. On phones,
creation selects the new section tab. **Edit section** opens the same dialog for
an existing section's name and name-matching rule. Failed saves retain the draft.

A manual section's header **+** and empty **Add channels** action open an anchored searchable
checkbox picker. The desktop picker has a full-width top search, no visible title or
description, and a height-bounded scrollable channel list above its fixed actions.
On a cold cache it lists the channels the directory has read so far, with
**Loading channels…** under them, and can add any of them before the rest arrive.
Additions retain successful writes when part of a batch fails.
In **Edit section**, enable **Match by name** to show **Name contains** and a live
match count with a preview list. Existing rule sections show the current pattern
for editing. Matching is literal and case-insensitive.
Shared sections show a people icon; saved name rules show a funnel.

A section uses either hand-picked channels or a name rule, never both. Enabling
**Match by name** in a populated manual section warns that saving replaces the
hand-picked list; **Replace channel list** confirms the change. Cancel or turning
matching back off before saving leaves picks untouched. Saving clears the manual
assignments without deleting channels.
Rule-based sections hide Add channels and reject manual assignment or drag-and-drop;
edit their rule to change membership. Shared sections can include viewable unjoined
channels in their verified team; personal sections remain participant-only. The
additive section API keeps unjoined visibility separate from legacy labels used
when the flag is off.

Custom section menus contain Edit section, Add channels for manual sections,
Visible to, Sort, Display, Mark all as read, notification controls, and Delete.
Click and right-click menus share the same controls and isolate menu loading from
the sidebar. Editing actions require verified access; unavailable scope transfers
are hidden. **Visible to** uses a checkbox layout but permits only
**Only me** or the current team. Checking one replaces the other. Multiple-team
visibility needs a separate storage-model change. Scope transfers preserve the
section ID, validate complete channel eligibility, and confirm removal from the
team's sidebars. Personal sections accept joined team, public, and private
channels; shared sections stay restricted to their own team. DMs are excluded.

**Sort** remains personal. **Display** contains **Unread only** and default-on
**Unread when collapsed**. Toggling either leaves the submenu open. Filtering
never changes assignments. Favorites retain Custom order and drag reordering.
**Mark all as read** applies to the section's complete current membership, including
unloaded and filtered channels, without touching notifications from other sections.

**Mute all channels** opens the existing snooze durations with end times,
**Until I turn it off**, and **Custom…**. Custom uses the existing natural-time
snooze picker, rather than a separate calendar implementation. Muted sections
offer **Unmute all channels**. These actions affect only the viewer's current
complete membership, including unloaded and filtered rows, never later additions.
Built-in lists include joined channels only; Favorites targets channel favorites.
While a cold cache is still filling the directory, a built-in section's mute
control is disabled, since whether its channels are muted is not known yet.
Bulk writes retain successful chunks on partial failures. Channel row menus use
the same durations under **Mute notifications**, with a muted bell for Mute and
an ordinary bell for Unmute. Preset end dates and times align with the menu's right
content edge.

For a channel or group chat (not a one-to-one direct message) the same submenu
starts with **Only @mentions**, on desktop and in the phone drill-in page. It
silences every notification from that channel, web and push, except a message
that @mentions the viewer directly; replies in a thread they took part in,
reactions and document mentions stay silent, and the channel shows no unread
dot for them. The option shows a check while on, and choosing it again returns
the channel to notifying for every message. The rail row and Home row show an
`@` in place of the muted bell, and Settings → Notifications lists the channel
under **Mentions only** with **Notify for all**. Mute, snooze and mentions-only
replace each other; a snooze that expires returns the channel to all messages.

### Notification Settings (`enable-channel-notification-settings`)

With the flag on, a channel's menu (rail row, Home row, the open channel's
title menu) has two entries in place of the one above, in a group of their own
between separators; section heading menus and the phone sheets group them the
same way:

- **Mute** holds the time-based choices: **Until I turn it off**, the snooze
  presets and **Custom…**. A muted channel shows **Unmute** with why beside it
  ("Until 3:00 PM", or "Muted by Engineering" when every section holding it is
  muted). Unmuting a channel its sections mute keeps that one channel
  notifying inside them. **Only @mentions** is gone from Mute.
- **Notification settings** shows the current choice under its name and is
  one choice: **All messages**, **Messages involving me** (thread replies,
  @mentions, calls and join requests; no top-level messages or reactions),
  **Custom settings…** or **Nothing**. Custom opens a dialog with six
  checkboxes (Top-level messages, Thread replies, @mentions, Emoji reactions,
  Calls, Join requests) under where the settings come from ("This channel" or
  "Inherited from Engineering"); the choice shows Custom whenever the boxes
  match no preset. A channel either inherits every kind from its sections
  (the submenu then starts with **Inherited from Engineering**) or has its own
  full set: any choice on an inheriting channel saves all six on the channel.
  **Use section default**, first in the submenu with what it gives ("All
  messages · Engineering"), hands them all back. Document mentions follow
  top-level messages outside a thread and thread replies inside one. Nothing
  differs from Mute: it has no duration, and Mute still silences everything.

Sections (Favorites, Direct messages, the team section and custom sections,
never All channels) have their own **Mute** and **Notification settings**,
stored on the section, so channels added later follow them. A channel notifies
for a kind when any section holding it allows it, its sections mute it only
when all of them are muted, and an untouched section allows everything. A
channel with its own settings ignores its sections' kinds. Changing a
section's settings when some of its channels have their own different ones,
or muting or snoozing it when some are set to keep notifying in muted
sections, first opens **Some channels have their own settings**: the channels
listed unchecked, **Select all**, and **Cancel**, **Override** (the checked
channels follow the section) or **OK** (save, keep theirs). Rows show only the
muted bell (for channel or section mute), never an indicator for notification
settings. On a phone, the long-press sheet and the title menu drill into the
same choices, with the current choice at the end of the Notification settings
row, and Custom settings drills into the six kinds as toggling rows; custom
sections' option sheets do the same, but a section's Custom page saves (and
checks its channels) once when you leave it. Built-in sections have these
controls on desktop only. A channel with a legacy mentions-only setting shows
its own settings with only @mentions until its settings are next changed,
which replaces it.

**Add to section** lists eligible sections with checked membership, then New
section. Rule-only matches stay checked and read-only; edit the rule to remove
them. Explicit assignments remain exclusive within each scope; personal and
shared assignments stay independent. Deleting a section never deletes a
conversation or changes channel access. Reordering, heights, sorting, and
Display remain personal.

### Phone sections (flag on)

The phone list reuses Home rows and the existing large favorite circles with
unread dots. All loaded channel favorites retain their saved order in one sideways
scrolling row; swipe horizontally to reach favorites beyond the viewport. All is
selected initially, followed by DMs and custom sections in personal display
order. All excludes pins except incoming-call rows;
the shared list renderer owns that exclusion so ringing pins retain their Join
and Decline actions. Other tabs retain their pinned members. The shared `PillTabs`
control sits below Favorites and above the conversation list, scrolls horizontally,
and reveals the selected section. Favorites and pills scroll with the list. People
and funnel icons match desktop. For a viewer on a team, the DMs tab lists the
desktop's **Team** and **External** groups under plain headings, with the same
membership and Team hint; the headings don't collapse.

Search uses the existing dock Search; Chat has no separate search button or
in-list search field. Opening conversations retains latest-message navigation,
top-level read marking, incoming-call actions, and pull-to-refresh.
Already-resolved section members stay visible and openable while the remaining
members load or refresh; the initial spinner appears only when no matching rows
are available. A failed member lookup keeps available rows and offers Retry.
For a large name-matched section, verify that selecting it, switching back to All,
and refreshing membership keep the section pills and app navigation responsive.

Long-press a custom section pill to open its settings without changing the selected
section. A short tap selects it; scrolling cancels the hold. There is no separate
more button. A keyboard or pointer context menu opens the same settings.
Visible to and Sort use the shared mobile filter drawer's expandable groups and
choices. **Unread only** is an always-visible toggle outside those groups. Phone
sections do not collapse, so the drawer has no Display group or Unread when
collapsed setting. Mute opens the shared presets with Back, not a nested submenu.
Editing, notification actions, and deletion use separate drawer groups.
Sharing uses the verified current team, including when no other shared sections
exist. **Edit section** closes the options sheet and opens
the shared creation/editing dialog with the same replacement warning. Rule matches
appear directly in a bounded list on touch devices rather than requiring hover. Add channels
opens the shared full-height picker above the options sheet with Cancel and Done;
choosing rows keeps search focused, and Cancel discards the draft without closing
the options sheet. A deleted selected section falls back to All. Phone selection is transient, not a
new persisted preference.

Verify desktop and touch-phone widths in both themes, flag-off restoration,
keyboard naming and cancel, checkbox scope replacement, anchored picker focus,
collapsed unread rows, name-rule previews, join and search ordering, mute
presets/custom times, and phone tab deletion. Check scope transfers and partial
assignment failures with signed-in accounts; fixture data cannot establish
server authorization or cross-account cache isolation.

### Creation actions

The sidebar's **New** dropdown spans its button's full width.
**New** offers separate **New channel** and **New direct message** actions in
both sidebar layouts. **New channel** opens the existing
[name, visibility, and optional invitations flow](#create-a-channel).
**New direct message** opens the draft message's recipient picker: people,
external email addresses, available agent personas, or one channel or group
chat you belong to (see [Create a channel](#create-a-channel)).
The sectioned sidebar also offers **New section** in the same menu.

Check each creation action with the sidebar flag on and off; changing the layout
must not change the creation flow.

Standalone quick calls retain a separate `Live` list below the rail's toolbar;
this list does not contain channel-call indicators. It stays visible while
browsing sections and searching, and disappears when no active quick calls remain. Entries are titled
`Call with <creator's name>`. Clicking a call opens
its camera/microphone setup at `/app/meet/join/<token>`; it does not join immediately.
Live rows use the shaking incoming-phone icon, respecting reduced motion.
The Channels navigation phone indicator appears for active channel calls or
active quick calls visible to you.
This list includes calls you own, joined, or were invited to during the current
live session. Declining or letting the incoming popup expire stops ringing but
keeps that active call available here. The invitation does not carry forward to
a later session of the same reusable call link.
Leaving and rejoining keeps the row available while another participant remains.
When everyone leaves, the session ends; reopening its link starts a new session.
If a restored Chat selection is already open in another view, its preview stays
closed but the saved selection is retained. Close the other view, then select
the conversation again or reopen Chat to restore its preview. Verify that an
unrelated rail preference change while blocked does not erase the saved selection.
While reading older history or composing in the preview, incoming notifications
(including ones for other channels) must not jump to latest, blank/refetch the
messages, or revoke composer focus. To check this, leave an unsent draft in a
preview scrolled into older history and deliver a notification. Selecting another
conversation or explicitly navigating to a message must still work.
The sidebar search action expands a field under the title. Search results replace
the section list with compact conversation rows and preserve the selected
channel. Closing search restores the section list and scrolls to that selection
when available. Search merges the channel directory's joined channels (on a cold
cache, those it has read so far) with authorized service results, deduplicates
by channel ID, and retains loaded unread metadata.
Clearing the query restores ordinary pagination.

Each primary channel list and the DM panel keeps its own persisted sort:
last viewed, last updated, or date created. Custom section channels follow that
section's selected sort, defaulting to alphabetical order. Loading failures show
Retry without hiding already loaded rows.
Loading another page must preserve keyboard focus and scroll position.

Arrow Down / `j` follows visible rows, including section headings. `h` / `l`
collapse or expand the focused section. `[` / `]` jump between primary and custom
section headings, including the DM heading. Paging at the last loaded channel
retains focus until the next page arrives.
From a custom-section heading in the middle of the list, use both `[` and `]`;
each shortcut must move to the adjacent heading rather than the Team channels
heading.

With sections disabled, every touch width shows the Recent conversation feed, with channel
and DM message previews. Rows use Home's touch row: the unread dot in the left
rail, a 44px avatar, and a divider inset to the text column. The first six
favorited channels (favorite order) are pinned in a three-across grid above the
feed, iMessage style, and leave the feed below; tapping a pin opens it and a
hold opens its action menu, where Unfavorite unpins it. There are no view tabs or reserved tab-header space;
older saved tab selections and mobile-tab links cannot change the list. It loads
more as the list approaches the end and supports pull to refresh. With sections
enabled, both touch widths show All, DMs, and personal/shared section
tabs with horizontally scrolling favorite pins instead of the three-across grid.
Rows use the same touch highlight as Home and Email: taps retain feedback while
opening, holds stay highlighted for the action menu, and scrolling or cancelling
a touch clears the press highlight.
The mobile dock Search button opens the independent Search route. Its Channels
and People categories search the joined channels of the channel directory, cached channel names,
and people directly; the conversation list does not constrain results. Full-text search is explicit,
and People uses the existing channel-content scope. Closing search resets its
session; the conversation list retains its browse pagination. See
[Search](search.md) for mode, keyboard, and session-reset checks.
Open an unread conversation from the mobile
list and return to the list: all notifications on top-level messages should be seen,
including mentions and reactions older than the global feed's loaded page.
Replies and mentions inside threads remain unread. Channel-view unread badges
only represent top-level messages and mentions; unread replies and reactions do
not contribute to that badge. Top-level reactions are still marked seen on open. Verify an older unread root behind a newer reply still badges.
Inbox retains its own thread-stack behavior.

Each ordinary conversation click opens the bottom, including re-clicks,
shift-clicks, mobile opens, reloads, and favorites. Explicit search hits and message
links still open their target. Each accepted click marks top-level notifications
from the full loaded edge seen; an abbreviated list edge is never sufficient.
A rejected selection or unavailable split must not mark the conversation read.
Non-participant rows retain their membership status and do not mark notifications.
Shift-click and the row menu's `Open in new split` open a loaded row without
waiting for notifications: hold the single-channel `SoupNotifications` request
(`UPDATED_AT`, limit 1) and the split must still appear at once. Its full edge
loads after the open. A failed load leaves the split open and skips that marking;
messages on screen still mark themselves read as they become visible.
Shift-click a favorite whose channel is not loaded in the rail: its membership
and full notification edge load before the split opens with the same top-level
read policy. Selecting another channel while that request is pending must cancel
the pending open; failed lookups must not open a split or mark anything seen.

The app-shell Chat badge lights for an unseen
top-level message or a mention, thread mentions included: what can make a channel
unread in the sidebar or show a mention count on its row. A thread reply, a
reaction, a ping or an invite leaves it dark (see
[Notifications](notifications.md)). To check, have another account reply in a
thread you are part of: the badge stays dark and Notifications lists the reply as
unread. Then have them mention you in that thread: the badge lights and the
channel's row shows **1**, under **Unread only** too.

Merely rendering that badge, subscribing to realtime notifications,
or applying local read/done overrides must not start the full `SoupNotifications`
feed. Check this with document-mention notifications disabled too (the production
default): mention cleanup must wait until a real data/status reader activates the
feed, then continue cleaning up loaded mentions. Full notification selection and
pagination remain unchanged. Automatic/debounced read markers log failures and
leave failed reads unread; they must not produce unhandled promise rejections or
block the separate email read marker. Cold bulk actions wait for loading
and report failures rather than treating pending data as an empty list. The
Inbox badge still uses its own full Soup query for channel/thread membership.

Channel lists request at most one unread message notification
per channel through an aliased, filtered `notifications` edge. An empty edge means
no unread messages; invites and call notifications do not light the dot. Recent
cards still use the latest-message preview. Full notification edges load only for
an opened unread conversation, so mark-read and message targeting retain their
complete top-level inputs in Chat and thread-scoped inputs in Inbox. Reopening
a conversation must refresh that full
edge even within 30 seconds; mark-read waits for the refresh rather than using
older cached notifications. Failed server lookups and successful server lookups with no matching
channel show **Conversation unavailable** with **Retry**, never permanent loading.
Retry rather than marking just the one unread witness. Repeated mobile taps must
open the last selected conversation, not a slower earlier request.

Channel rows also show how many unread `channel_mention` notifications the viewer
has there, thread replies included, from a second filtered edge (`unreadMentions`,
limit 10, shown as **9+** above nine). The edge reads notification state, so a
mention clears when it is marked seen: opening the channel clears top-level
mentions, and a thread mention stays counted until its thread is read. On desktop
the count replaces the row's unread dot, including Favorites; on phones the list
row keeps its leading dot and puts the count under the timestamp, and pinned
favorites show the count in place of the dot. Rows from other projections,
including the channel directory's, show no count. To check, have another account mention you in a
channel you are not viewing: the row shows **1** without a reload, and opening the
channel clears it. Then mention yourself in a thread reply, open the channel
without the thread, and the count should stay.

Confirm a channel, type a draft, then fail a refresh with an
uncoded GraphQL error: the draft stays, and the background retry recovers without
a manual refresh. Deliver repeated empty
cache projections: the composer must remain mounted. A fresh server absence must
hide it, a cached positive row must leave it hidden, and a fresh grant must recover
it. See the [desktop fixture](assets/channel-access-cache-desktop.png) and
[phone fixture](assets/channel-access-cache-phone.png); these show synthetic data,
not a full app session.

Opening also refreshes that channel's bounded unread edge in the same request.
Read a DM on another device while its web sidebar retains an unread dot (for
example, with the read-status websocket update withheld), then open it on web.
The dot and DM unread count must clear without reloading, even when the complete
unread response is empty and no mark-read mutation runs. Another unread DM must
keep its dot.

Check cached Home → Chat navigation, section browsing/search, and unread state after a
read, a new notification, deletion, and reconnect, without reloading the page.
With the mark-read response delayed, channel/DM dots, section counts, and new-activity
targets should clear as soon as the local read is applied. A failed read restores
them; a stale unread response for that same notification must not relight them.
A different unread notification must still light the dot. With the normalized
cache enabled, a new channel message notification writes its unread relationship
and adds the channel to the cached Chat badge page locally. Delay the following
HTTP refresh: the channel dot and Chat badge must appear before that response,
without a reload. Also test an initially empty badge page, duplicate deliveries,
multiple channels, and a notification arriving during a read. The local write
must not replay other channels' read states. Invites, calls, and already-read
notifications must not light message dots. Background refreshes still reconcile
the bounded edges and recover missed updates on reconnect; an unavailable/cold
cache falls back to the network path. These updates must not activate
an otherwise-unused full notification feed. Cache reads remain asynchronous:
a brief spinner can still appear, but cached rows must not wait for a background
network refresh. Conversely, `cache-and-network` refreshes must start without
waiting for a busy cache worker. Successful foreground query results display
before cache persistence finishes; a delayed acknowledgement must not replay old
rows or overwrite an optimistic update. Check initial and continuation pages with
a slow cache, overlapping refreshes, and leaving/reopening Chat during a write.
A cache write failure must not discard successful network rows. Mutations and
cache-only hydration still wait for their durable/cache-projection work.
A late cache snapshot must not replace newer network rows. Check a cold offline
open too: a cache hit arriving
after the network failure must remain usable without erasing the refresh error.
If more unread notifications
remain, the limited edge must refresh to the next one rather than staying empty.
Refreshing unread indicators while composing must preserve the conversation,
scroll position, and input focus. To check stale-cache recovery, mark notifications
read/done in another tab, then repeat the action in a stale tab. Empty or partial
changed-row responses must still reconcile mounted Soup and notification readers,
without resetting loaded pages or starting an unused global notification feed.
With the normalized cache, a Done writes the rows it left out as done
(`confirmEntityNotificationsDone`), and a mark seen that left out a row the tab
showed unseen reads every reader again; otherwise only readers the cache does not
maintain are read again.
Undo must use only the mutation's returned IDs, not IDs from the subsequent refresh.
The backend must support the new edge arguments before deploying the frontend
that requests them.

## Call lifecycle

The active-call panel above the composer, the channel's call tab, and floating
call controls share one session. Joining from the panel switches the current
channel surface to the live call. Repeated Join clicks while connecting should
produce one connection; leaving from either control ends the same call. Navigate
away and return while connected to check that the call and its controls remain
usable.

The call header shows the live waveform and elapsed time, with Copy meeting link
and Invite on desktop. Media controls stay centered below the tiles; Chat opens
from its own adjacent toggle. The full-height panel has Chat and People tabs,
with a desktop close action and a shared phone sheet. Narrow panes use compact
controls and an inset chat overlay covering the whole call. Phone calls hide
the dock, retain Back and the channel title, and keep their compact controls
visible. Back returns to the app without leaving. Camera-off tiles use neutral
initials; the speaker has a success-colored outline.

Away from the call, the desktop rail opens its participant/control popover and
can show a draggable mini player. Phones show a compact call island above the
dock without replacing the current composer. Channel-call live and ringing
indicators live on conversation rows; the separate `Live` list is only for
standalone quick calls. See [Calls](calls.md) for controls and sharing semantics.

Signed-in participants in channel, quick, and scheduled calls use the same chat
panel. Guests in quick and scheduled calls use that same chat without signing
in, while they are connected to the call; see [Calls](calls.md) for what a guest
can do and see. Each call session has one persistent message thread;
signed-in participants use the
shared message composer, attachments, reactions, and message actions. The `@`
menu offers Macro and available owned and team agents. Mention an agent and send
to invoke it in the call thread; follow-up mentions use the same thread. Reply
on your own or another participant’s message inserts a quote into the bottom
composer while preserving its draft and attachments. Enter sends; subsequent
messages and quoted replies join the same thread. Clicking a quote highlights its
message in the live chat; Shift-click opens its durable saved-call link. Participants see new messages without reopening the panel.
Check simultaneous first sends from two participants, edit/delete/reaction
updates, a retained unsent draft after toggling chat, and a new incoming message
while scrolled into history.

After the call ends, its recording page shows a read-only **Call chat** below
the transcript. A copied chat message link opens
`/app/call/<callId>?call_message_id=<messageId>` and highlights that message in
the recording's chat. Clicking the highlighted message clears the target from
the pane's route while leaving chat expanded; verify this on standalone and
Drive recording pages. A transcript search result clears any earlier chat
target in that pane. In an already-open Home call preview, follow a second
message link and then open the call without a message target: the highlight
must move to the second message and then clear without remounting the preview.
After following a message link, scroll away and follow that same link again:
the view must return to the message. Check repeated links in Home, Drive, and
standalone recordings, and repeated quote clicks in live chat; navigation must
preserve the mounted thread and any unsent draft.
A new call in the same channel starts a separate thread.

An initial missing thread means the call has no messages yet. If a later chat
refresh reports the thread missing or access denied after messages loaded,
show the retry error and hide the stale thread. Verify that it never shows
the empty-conversation prompt alongside cached messages. A transient server
error may retain readable messages; Retry restores the thread when access
and the request recover.

For recovery checks, keep another participant connected and briefly interrupt
the first participant's network. Recovery may rejoin that same live call. It
must not start a replacement call if the original ended, or rejoin after the
user chose Leave. A failed join must restore the Try again control even if
background cleanup is slow.

If another call prevents joining, the error should say to leave the current
call first. Trying to join another channel must keep the current call connected,
with its participants and controls intact. A restored live session must clear
any earlier join or recovery error. Failed Join, Call Again, and Leave actions must not produce unhandled
promise rejections.

On iOS, ending a call during connection must leave Join usable. If CallKit
restores or answers another call while an earlier join or leave finishes, the
controls must follow the current native call; finishing the old operation must
not restore the old call or remove the new call's end handler.
An empty native snapshot before the first media update must not cancel a new
join. Once native has reported the session, disconnecting or ending it must
cancel pending connection/recovery and allow a new join.
Cancelling after a token is issued must also remove server membership, even if
media has not connected yet. Repeated end events share that cleanup; a newer
native call must survive while cleanup for the cancelled attempt finishes.
Restore the same channel while transport cleanup is pending and check that no
server leave is sent for the restored session. Join must also accept a retry
during cancellation cleanup. If a server leave was already sent, the retry
shows Connecting and waits for that request before registering again.

## Channel tabs

Private and team channels show an `Invite` button on the right of both the
split header and the inline conversation header for current participants. On
mobile it renders as its own floating glass pill next to the `Call` pill (the
split header is `pointer-events-none`, so the button must sit in a
`HeaderIsland` to be tappable). Click it to open `Invite people to <channel>`
using the standard dialog at the top of the viewport, matching the create menu
and create-channel dialog (a drawer on mobile). Choose `Add all members of
<team>` to add current teammates once, or `Add specific people` to search
teammates and enter external email addresses using the same recipient picker as
channel creation. Existing channel members are excluded. `Add` submits; Cancel,
Close, or Escape dismisses without sending. Failed additions preserve the
selection for retry. The team option is disabled when no team is available.
This action does not enable team auto-join. Check opening and reopening,
switching options, keyboard recipient selection, external email chips,
cancellation, and focus restoration before sending invites.

Inset tabs sit in the channel header:
`Messages` / `Attachments` / `Calls` / `Participants`.
`Ask Macro`, `Invite`, and `Call` actions remain in channel headers, with the
live-phone-call exceptions described above. On desktop both the inline
conversation header and the split header (the channel block, which the
Notifications preview shows) show them left to right as
`Ask Macro`, `Invite`, `Call`, after the live viewer avatars; `Ask Macro` is the
same button a document header shows before Share. The channel title menu (the
`...` after the name, or the split title's menu) also offers `Ask Macro` on every
platform; phones show it only there. On narrow desktop panes, the tabs collapse from text labels to icons. Standalone mobile channels
keep view selection in the title menu. In both a single channel and an adjacent
channel split, the message composer stays fully visible at the bottom. The
`Calls` tab lists
recordings for that channel
(same rows as the Calls soup view, filtered to this channel). The live `Call` tab
appears while a call is in progress. `Ask Macro` opens a new chat pane with the channel
already @mentioned as context (see ai-chat.md). On touch, at every width, the title menu is a
drawer (`SoupEntityActionsSheet`) with the view choices above the actions. Each
choice has one leading icon; the live `Call` choice uses the same waveform as
its desktop tab, with no second waveform inside its label. Clicking the radio
input can time out — click the adjacent label text instead.

On phones, the active call's own channel hides the bottom floating call pill.
Its Messages tab shows the call-in-progress banner above the composer, with
`Return to call` for a joined call and `Join` otherwise. The banner shares the
composer's horizontal gutters and keeps its 8px gap above the composer. Its
success tint sits on an opaque `surface` base in light and dark themes; scroll
messages behind it to check that message content does not show through.
Other channels and views retain the floating pill.

In the Chat workspace — and wherever a channel opens inline inside another
view's detail stack (a channel mention followed from the email view, say) — the
conversation renders an inline detail whose top bar holds the channel avatar
and name, the same inset tab strip, live viewer avatars, and the `Ask Macro`,
`Invite`, and `Call` buttons. An ellipsis follows the name — after the breadcrumb where
the host supplies one, as in Home — and opens the same entity actions as
right-clicking the conversation's rail row: `Open in new split` (when available),
`Rename`, `Set channel picture`,
`Remove channel picture` (only when the channel has one),
`Favorite`/`Unfavorite`, `Mute notifications`/`Unmute notifications`,
`Remind me`, `Copy Link`, `Copy ID`, then `Ask Macro`. A channel can
therefore be favorited or given a picture without finding its row, from Chat and from every view that
opens one inline. The menu appears once the conversation itself has loaded,
reusing a cached conversation without another activation fetch. Opening the
conversation still refreshes its unread notifications. The split's own title
`...` menu offers the same picture actions and `Ask Macro`.

`Calls` tab: recordings, transcriptions, and summaries for this channel. Click a
row to open the call. The search field above the list matches call names and
transcripts in this channel, from the first character.
Empty copy: `No calls in this channel`. No matches: `No results for "…"`.

Leaving from the channel's call controls switches to `Messages` immediately.
Disconnect and server cleanup continue after that switch; slow or failed RTC
teardown must not leave the channel showing the join screen.

In a live call, controls stay centered beneath the participant area when chat
opens beside it. Microphone, camera, and background controls each have an icon
button on the left and a settings caret on the right, separated by a divider.
The icon toggles the feature; hover previews settings and the caret pins them.
Check both chat states and narrow layouts, including Escape and keyboard focus
in settings. Camera-off tiles use a subtle gradient from the profile picture's
average color; missing or unreadable pictures keep the neutral panel background.

`Participants` tab keeps people and bots within the available page height, with
separate scrolling lists and fixed search/invite controls. Team access appears
between them when available. Search uses the shared
input group; add, invite, and new-bot actions use neutral outline buttons.
The bots section stays compact with few or no bots. Search by display name,
email, or role and clear the search to restore the list; scrolling a long member
list must leave the bots section and participant controls visible.

`Participants` tab:
- `Copy invite link`, participant search box.
- Add: combobox `Add participants by name or email` + `Add Participant` button.
- Dividers frame the Add Participant controls, not the scrolling list. Each row shows the display name above the
  email, both on a single truncated line without text tooltips, and a
  title-cased role badge on the right. Click anywhere on the row or focus it and
  press Enter to open the DM; Shift-click opens it in a new split.
- The separate `Remove participant` button never opens the DM (owner and current
  user show `Cannot remove participant`, disabled).
- Team access: `Team channel` switch (disabled until you belong to a team).
- Bots: `New bot`, `Search bots by name or handle` combobox, `Invite bot` — webhook-powered channel
  participants.
- Bot rows match participant rows: name above a truncated handle/description,
  a `Bot` badge, and a row link that opens the bot. Copy webhook and Remove are
  separate actions that do not open the bot.

On touch devices, this page uses `People` / `Bots` / `Settings` bubble tabs.
Bots appears when bot management is enabled; Settings appears for channel owners
and admins when team settings are available. People keeps search and the compact
`Copy invite link` / `Add participants` buttons above a virtualized scrolling list.
`Add participants` opens a bottom sheet; Bots has its own full-height list and an
`Invite bot` sheet. Bots uses the same search toolbar and plain rows as People;
`Search bots` filters existing bots by name, handle, or description, with compact
`New bot` and `Invite bot` actions beside it. The fallback New button is hidden
throughout this page and returns when leaving it. Channel views have no floating
AI composer. Both sheets use the standard mobile keyboard-aware layout and
close after a successful add. Check switching tabs, closing/reopening both sheets,
and scrolling a long participant list above the bottom dock, with and without the
keyboard open. An invite-bot request from the channel menu opens the Bots tab and
its invite sheet.

## Incoming call ringing

For cross-tab ringing checks, sign the recipient into two tabs and start a call
from another account. Both tabs may show the incoming call; only one should play
the chime. Closing the audible tab lets the other take over while the call is
still ringing. Answering or dismissing stops ringing across tabs. An unanswered
call stops ringing after 30 seconds, including after a tab takes over.

Declining is per user and per device set, not per tab: the sidebar `X` and the
rail `Decline` button send `POST /call/record/{call_id}/decline`, and every other
signed-in device of the same user (other browsers, the iPhone's CallKit ring)
stops ringing via `call_declined`. Declining on the iPhone lock screen does the
same for the browser. Other channel members keep ringing, and the call stays
active for them. Closing only the browser notification toast silences the chime
without declining.

## Onboarding channel

New users get `Macro Support x <name>` seeded with a welcome message that @mentions them —
useful as a guaranteed-existing channel in tests.

Locally sent channel messages and thread replies enter with a brief upward slide
and fade, without bubble scaling. Opening history or remounting a row does not
replay the effect. Reduced-motion preferences disable it.
Consecutive messages from the same sender should enter in their grouped layout,
without briefly showing an avatar/header and collapsing after acknowledgement.
Check this with a delayed send response in both the channel and a thread, sending
each follow-up within five minutes of a confirmed message with no replies.
Messages from different senders, including bot messages triggered by different
users, should retain separate headers.

For mobile send regressions, keep the software keyboard open and send several
short and multiline messages consecutively. The keyboard should remain open,
the cleared composer should retain focus, and a pinned chat should remain at the
bottom through composer resizing and server acknowledgement. Check that restoring
the caret after send does not pan the page while the keyboard resizes. Repeat with the
keyboard's own dictation and check that sent text does not return. Scroll into history before an incoming
message or acknowledgement and verify that it does not pull you to latest.

For composer cleanup, repeatedly open and leave channels and threads, then
switch between touch and keyboard/mouse input. Retired composers must not keep
reacting to input-modality changes. Memory-pressure crashes still require an
iPhone run with the app's native memory diagnostics.


## Channel pictures

Channels and group chats can have a custom picture. Anyone who can `Rename` a
channel can also set its picture: any active participant of a named channel,
from the channel's rail context menu, the Chat title ellipsis, or the split's
own title `...` menu. The create channel dialog also offers one on its first
step (see [Create a channel](#create-a-channel)). Direct messages can be neither
renamed nor given a picture. Choose `Set channel picture` to add or replace a
picture. Select a PNG,
JPG, WebP, or GIF up to 16 MB. The upload must finish before the picture is
saved; the server accepts only supported images uploaded by the person setting
the picture. An error leaves the previous picture in place. When a picture is
set, the menu also offers `Remove channel picture` to restore the standard
channel icon. The picture
beside the title is display-only and also appears in shared channel rows.
Picture changes refresh other participants' open sessions, including after
reconnecting.
A team channel the viewer has not joined shows its picture without editing
controls. One-to-one direct messages
continue to show the other person's user picture.

Opening the slash menu with `/` lists Normal Text, headings, and the other
Markdown options before Query and Database. Typing `/query` filters to the Query
action; `/database` creates a new database and inserts its editable card.
Typing `/prompt` inserts a prompt block; sent messages show it as a card with
an agent picker and **Run**. See [Prompt blocks](documents.md#prompt-blocks).

When Databases is enabled, type `/query` in a channel message or thread reply and choose **Query** to insert a live question. Ask with Enter or the Ask button, then accept the answer before sending the message. Enter in the question box belongs to the question and must not send the channel draft. Recipients can read the live answer subject to their database access. Database @ mentions in message composers remain compact; **Expand** turns one into an editable database card.

## Downloading channel videos

A message video holds one box from its first frame: its stored shape, at most
480px on its longer side but never under 160×80 (room for its controls), or
480×270 (16:9) when the attachment carries no size, the video contained in it.
The message does not change size as the video's metadata loads or when it
plays inline.

Video messages show **Download** over the player on hover or keyboard focus;
the control stays visible on touch devices. There is no footer below the video.
The expanded viewer has the same action. These retrieve the original bytes and
filename from static-file metadata; they do not record or transcode playback.
If the metadata is unavailable, the fallback extension comes from the response
MIME type. Linked video preview cards also offer Download, using the document's
current version, name, and file type. See [Downloading files](files.md#downloading-files)
for progress, cancellation, retries, and mobile save/share verification.

Opening or reopening the expanded video viewer focuses the video. Press Space
to pause or resume immediately. Tab moves through the native player controls
and viewer actions; focusing Download explicitly still allows keyboard downloads.
With the video focused, Escape closes the viewer and returns focus to the
thumbnail that opened it.

## Pending message drafts

Sending clears the composer immediately while delivery is pending. If delivery
fails and the composer is still empty, its text, mentions, and attachments return.
A new draft typed during delivery stays intact if the earlier send fails. Verify
this with both the Send button on a phone and the desktop composer.

For tab performance QA, switch Attachments → Calls → Participants → Messages
in both the routed channel and a block split. Each actual selection should
produce one `channel.tab` interaction with its `channel.*.view` child; repeat
the current selection and confirm it does not create a new interaction.

# Settings

## Settings — `/app/settings/<section>`

### Slack archive import

Temporary message storage recovers closed IndexedDB connections without restarting
the import or deleting staged history. Verify closure between staging batches and
between cursor pages: all messages must remain ordered, deduplicated, and within
the original byte limit. Cancellation and cleanup still work during recovery.
Deleted or replaced scratch databases fail the old import instead of silently
continuing with incomplete history; its cleanup must leave a replacement intact.

In **Integrations → Accounts**, the **Slack export** row appears only for team admins
and owners. Select an export ZIP, filter the grouped conversation
picker, optionally show archived conversations, and use Space to toggle focused
checkboxes. **Select all visible conversations** preserves selections hidden by
filters; unchecking it or **Clear visible selection** clears only visible selections.
Rows show stable Slack IDs
so duplicate names remain distinguishable. Counts are advisory when available,
otherwise “not yet counted.” Discovery moves keyboard focus to the filter.
Slack file/canvas discussion folders (`FC:<file-id>:<title>`) are ignored, not
imported as channels; their presence must not prevent channel discovery.

Review email attribution and external membership implications, choose whether to
include history, and confirm the immutable Slack workspace binding before
**Import selected channels (N)**. At least one selection is required. File selection
alone makes no server writes. Close/Escape or cancel before confirmation discards
the archive and selection without creating a job; reopening requires choosing a
file again. After confirmation the selected IDs/options are frozen. Closing and
reopening then retains the upload session; keep Team Settings open until it finishes.
The dialog restores focus to its opener, and polling should not blank Settings.

Use **Job history** (including older pages) for server progress after a reload.
It displays the persisted selected names/IDs/kinds, history option and selected
failures/skips without the ZIP. Unselected channels are not skipped work. Reload
recovers server tracking, **not interrupted local uploads**; finalize verified work
with skips or cancel and explicitly confirm a new import/token.
**Cancel import (keep partial results)** does not delete committed messages or
channels; running work may finish. An interrupted upload offers **Recover job
receipt**, then **Finalize with skips** or cancellation. Channel links appear only
when the server confirms current participation and the viewer's channel list
confirms access. Verify counters, errors and skip
reasons at narrow widths, using synthetic exports and a test backend rather than
importing customer data into hosted dev.

Committed import changes reach joined channel lists in other connected browser
sessions for current participants. Reconnect refreshes lists after missed updates.

For a release check, inspect the actual create request and then reload the server
receipt: both must contain exactly the selected Slack IDs and history option.
Select two rows with the same display name, filter both out, and confirm the
selected total remains unchanged. Cancel before confirmation and verify there
were no create, registration or PUT requests. An open job must reject tampered
registration/sealing of an unselected ID; a client-only picker test is insufficient.
Check desktop web and Tauri: opening Settings alone creates no ZIP worker, and
signed PUTs work without dropping checksum or conditional headers. A 412 upload
retry verifies the existing object instead of overwriting it. Keep an active job
open through websocket disconnect/reconnect to verify polling remains usable.
The [runbook](../runbooks/slack-archive-import.md) distinguishes fixture tests from
live-backend release gates and documents staging retention and recovery.

### Email signatures

Open **Settings → Email → Signatures**. Each inbox you can send from, shared
inboxes included, opens in **Preview**, using the same isolated HTML renderer
as the email composer. A shared inbox has one signature, so its row says it is
shared and a save changes the signature for everyone who sends from it. **HTML** lets you
paste or edit a custom signature without flattening its tables or spacing.
**Rich text** offers text formatting, links, and image uploads; opening a custom
HTML layout there asks before converting it. Switching views alone never changes
the saved signature. Pasting a custom layout into Rich text preserves its HTML
and opens Preview (ask to replace first when the editor already has content).
Choose **Save signature** to save edits and return to the canonical preview.
**Clear signature** removes the saved signature and the current unsaved draft;
after clearing, reopening Rich text starts empty. It leaves the inbox connected, while
**Remove inbox** in Accounts uses the existing inbox removal confirmation.
**Add to replies & forwards** saves that preference immediately. On desktop,
**Import from Gmail** in each Gmail inbox's header fetches that account's Gmail
signature and saves it right away, replacing any unsaved draft; a toast reports
when Gmail has no signature. Outlook inboxes offer Rich text and HTML editing
without a Gmail import action. The import action uses the inbox's provider,
not its email domain. Unsaved drafts
survive switching settings pages. On phones, the signature preview, replies/forwards
toggle, and clear action are available; editing and import remain desktop-only,
which the section says once in its description instead of under each address.
A Gmail inbox's send-as aliases are listed under it, indented, after one line
saying an alias without a signature uses the inbox's, each with the same
editor, **Save signature** and **Clear signature**; **Import from Gmail** and
**Add to replies & forwards** stay on the inbox row and cover its aliases.
Import also saves each verified alias's Gmail signature into that alias. An
alias without its own signature sends the inbox's, and clearing an alias's
signature returns it to the inbox's. In the composer, the signature preview
follows **From**: changing it swaps the preview without touching the message,
and a reply defaults to the alias the message was sent to.
Accounts list each inbox as its own row, followed by **Connect another Google
Workspace account** and **Connect an Outlook account**; Integrations shows the
same rows. Outlook appears only once `/link/email/providers` offers it to the
account (the `enable-outlook` flag); Integrations keeps an Outlook row with
Manage alone for an account that already has an Outlook inbox. Its **Email settings**
gear opens the dedicated page, and Email links to Notifications and Calendar.
Outlook and IMAP / SMTP are in beta: their Connect email chooser options, each
Outlook or IMAP inbox row, **Connect an Outlook account**, the IMAP connect row,
and their Integrations rows carry a **Beta** badge (`BetaBadge`).
With a composer open, save a changed signature or reply-signature preference and
verify its preview updates. Once the account refresh completes, reopen a composer
offline and confirm it uses the saved settings.

Regression check: import a nested-table signature, edit its source in HTML,
preview, save, leave settings, and reopen. Confirm the tables, spacing, and image
sizes survive in both settings and the new-message preview. Cancel a Rich text
conversion and verify the saved HTML is unchanged. Check the preview on a phone
and ensure a wide signature scrolls inside its own preview instead of the page.
Save a signature created in Rich text, reopen settings, and confirm Rich text
editing resumes without a conversion prompt.
With Gmail and Outlook inboxes connected, confirm only Gmail offers import
(including Gmail accounts on a custom domain), while both support HTML and Rich
text editing. Empty Outlook signatures must not suggest Gmail import.
On a Gmail inbox with two send-as aliases, save a signature for one only. In a
new message, switch **From** between the inbox, that alias and the other one:
the preview shows the alias's signature only for that alias, the typed message
stays, and the sent email carries the previewed signature.
Gmail keeps images pasted into its signature editor from a message as
`mail.google.com` URLs only that mailbox's session can load; import reads them
from the inbox's own mailbox (the message, or for sent mail its thread) through
the Gmail API and rehosts them. An image the mailbox doesn't hold still shows
the image import error; a rate-limited or transient Gmail read failure shows
the generic "try again" error instead.
Type an unsaved Rich text draft and clear it, both with and without an existing
saved signature. Reopen settings and confirm the editor stays empty and the
composer no longer includes a signature. A delayed clear must preserve a newer
draft, even if its text matches the old draft. HTML with `!important` styles must
still ask before conversion to Rich text.
Trace signature actions under `email.signature.save`, `email.signature.clear`,
or `email.signature.import`; the REST write and `email.settings.refresh` run
under that action, including the account catalog's durable refresh.

### Email read receipts

**Settings → Email → Read
receipts** lists each owned inbox with a switch that saves immediately. It is
on by default, and the section's only copy is "See when recipients open
messages you send." Messages sent from an inbox with it on carry an invisible
pixel; see [read receipts in a thread](email.md#read-receipts) for the status.

### Email row style

**Settings → Email → Display options → Row style** picks how Mail rows look on
this device: **Minimalist** (the default; an unread dot, the checkbox on hover)
or **Classic** (rows wall to wall with one faint line between them and above
each date group's first row, unread rows on a raised fill with bolder sender,
subject and date, and the selection checkbox always shown instead of the dot).
Below the tabs, an inert sample of two made-up rows (one unread, one read)
shows the chosen style, drawn by the real Mail row; screen readers get a short
description instead. The choice saves immediately and applies to every open
Mail list. Phones always show Minimalist rows, so the Row style row and its
search entry are absent there.

### Email thread order

**Settings → Email → Display options → Thread order** picks the order an open
thread lists its messages in on this device, on desktop and phone: **Oldest
first** (the default) or **Recent first**. It saves immediately and applies to
every open thread; see [thread order](email.md#thread-order).

### Mark email as read when opened

**Settings → Email → Behavior → Mark as read when opened** is on by default
and saves immediately on this device, on desktop and phone. Turned off,
opening a thread leaves it unread until **Mark as read** is chosen; see
[reading a thread](email.md).

### Email draft reply

With `enable-email-draft-reply`, **Settings → Email → Behavior** adds Draft
reply's rows under **Mark as read when opened**, saved on the server for the
person (all their inboxes) and immediately. **Draft reply model** (paid plans
only) picks **Free model**, the default and never billed, or a model on the
plan, billed to the AI allowance. **Draft replies to Focus emails ahead of
time** (off by default) shows only with `enable-email-focus`; while it is on,
**Ahead-of-time draft model** (paid plans) picks those drafts' model the same
way. A failed save puts the old value back and shows **Failed to update draft
settings.** See [Draft reply](email.md).

### Notification permission prompt

After onboarding, eligible desktop, Android, and web users see **Enable
notifications**. Select **Enable** to request permission through the native
notification provider on desktop and Android, or browser permissions on the web;
macOS uses its system permission dialog. **Not now** dismisses the prompt and
stops it returning on the next load, as does swiping it away on phones. It appears
with other persistent prompts, only on pages with the app's chrome: booking
links, calls and sign-in pages never show it, and opening one takes it away until
you return. On phones it stays under open sheets and their pickers.

### Notification snoozes

Open **Settings → Notifications** to see **Snoozed items** and their local resume
times. **Change time** opens the same searchable time picker used by entity
actions; **Resume** cancels a snooze immediately. Permanent mutes appear separately
under **Muted items**, with **Snooze instead** to replace one with a timed pause.

The Chat detail pane also supplies these commands for its current channel or DM;
focus the conversation before opening the command menu.

To mute an entity, right-click its row (long-press on mobile) and choose
**Mute notifications**. Select **Until I turn it off**, a timed preset, or
**Custom…** to open the searchable time picker. Multi-selection applies the choice
to all selected items. Cmd/Ctrl+K retains **Snooze notifications** as a direct
shortcut to that picker. Use arrow keys and Enter, click a preset, or type a future date/time such as
`2h` or `tomorrow 10am`. The next morning means the next local 9 AM; the weekend
preset resumes on Monday at 9 AM. The picker displays the exact local date and
time before saving. Escape closes the picker; before choosing a time, it makes
no changes.

Snoozing pauses notifications only: it does not hide, archive, mark read, or mark
done. Channel message/thread rows target their parent channel, matching mute.
The server enforces expiration even when no client is open. Displayed snooze
state refreshes when the window regains focus or a mute/snooze changes; the
client does not poll. A failed save keeps the picker open for retry; a successful
save appears in notification settings.
If only some selected items save, the picker shows the saved count and retries
only the remaining items. Closing it keeps any snoozes already saved.

On phones, long-press opens the entity actions drawer. Mute opens the same
choices in a drill-in page; Back returns without changing notifications.
The custom time picker uses the same responsive `Dialog`, width, and
`CommandMenuShell` as Cmd/Ctrl+K, with larger touch targets and tap instructions. Swipe the preset list when the
viewport is short. In **More views → Settings → Notifications**, item names and
deadlines sit above **Change time** and **Resume**. Saving or cancelling a picker
returns to the settings sheet. Start new snoozes from an entity's actions or
Cmd/Ctrl+K; Settings manages existing snoozes and mutes.

Design references: [Slack notification pause/resume](https://slack.com/help/articles/214908388-Pause-your-Slack-notifications)
and [Superhuman's keyboard-driven Remind Me picker](https://new.superhuman.com/remind-me-29124).
Macro applies the temporary pause per entity and keeps the entity visible.

### Calls

`/app/settings/calls`, in the Blocks group after Calendar. **Record calls** (on by
default) and **Ask people to agree before they’re recorded** (off by default)
apply to calls the person owns: channel calls they start and meetings they
organize. The consent switch is disabled, and reads off, while recording is
off; its own choice is kept for when recording comes back on. A failed save
puts the switch back and shows a toast. See
[call recording settings](calls.md#call-recording-settings) and
[recording consent](calls.md#recording-consent) for what each choice does to
a call.

### Task statuses

`/app/settings/tasks`, above the completion switches, behind the
`enable-custom-task-statuses` flag; with it on, Settings search also finds
**Task statuses**. With a team, the team's card comes first under the team's
name, then **Yours**; a teamless account has one card and no labels. A
member who isn't a team owner or admin sees the team card read-only under
"Only team admins can edit these statuses". Each card lists Backlog,
Unstarted, Started, Completed and Canceled. Until a catalog's first saved edit
of a built-in status, its card shows the built-ins themselves; that save gives
the catalog its own copies, which the card shows from then on, and other
catalogs keep the built-ins.

Click a name to rename it in place (Enter or blur keeps, Escape restores);
the glyph opens a color menu (category color plus twelve); the trash archives
it on save, and is disabled for the last Unstarted or Completed status ("This
category needs a status"). The plus beside a category adds a row with its name
field open (off, with a tooltip, at 50 custom statuses); a row left blank goes
away and never counts as a change. Drag a row's handle, or press the up or
down arrow on it, to reorder; only an unsaved status changes category, and
the arrow keys carry it into the next category past its category's end.
Archived statuses stay on the tasks that hold them and leave every picker.

Each card keeps its own draft. New, renamed, recolored and moved rows carry a
dot. Once a card differs from what is saved, a **Cancel / Save** footer
appears at its end and sticks to the pane's bottom while that end is below the
fold; it shows why Save is off for a blank or repeated name. Save shows a
spinner and disables the card; a failed save keeps the draft and shows the
error in the footer. Leaving Settings, switching tab, or (on phones) the
sheet's back, close, drag down or opening another page with unsaved changes
asks "Save task status changes?" with **Keep editing**, **Discard** and
**Save**; a failed Save there keeps the dialog open with the error. Save
there saves each changed card in turn. Closing the browser tab uses the
browser's own prompt.

In the phone settings sheet the cards show handles and pluses always. Tapping
a row opens its page: name, color grid, category (only for an unsaved status)
and **Delete status**, disabled with its reason beneath it when unavailable.
Tapping a category that cannot change adds its reason there too: "A saved
status keeps its category", or "This category needs a status".
Back returns to the card; a new status left without a name is not kept.

### Team membership

Team membership has no size cap, including free teams. Invitations and domain
auto-join must keep working beyond five members and the former stage-plan limits.
Free-team joins do not create a paid subscription, bill a seat, or grant premium
roles. Teams with an existing paid subscription retain their per-seat billing;
enterprise teams retain their billing bypass.
A team created or invited from while its owner is on a Pro trial bills through
that trial, so members who join get Pro, like on an active subscription.
A team is entirely free or entirely paid, and only its owner buys: nobody else
on a team buys a plan for themself. Joining any team ends the joiner's
personal paid plan at once, refunding the unused time to their card (a plan
still in its free trial just ends); a paid team then pays for their seat at
the plan new members get, and on a free team they become free. Before any
join (an emailed invite's **Accept Invitation**, an invite link's **Join
Team**, **Join** under **Team → Invitations**, or onboarding's team step), a
person with a personal paid plan sees **Joining ends your <plan> plan**:
"When you join <team>, your personal <plan> plan ends right away and the
unused time is refunded to your card. If you're still in your free trial, the
trial just ends. If <team> pays for its members, it pays for your seat; if
it's on the free plan, you move to the free plan too." **Join team** joins,
**Cancel** keeps the plan. Whether the team pays isn't known before joining,
so the copy covers both (`features/team-invitations/confirm-join-team.ts`).

On a local stack started with `--no-doppler`, verify free-team creation from a
fresh passwordless signup. It must work without Stripe credentials.

The invite dialog (**Invite Human** on **Team → Members**, or **Invite your team**)
starts with the team's **Invite link**: **Create link** makes one and copies it,
**Copy link** copies it after that. Anyone signed in who opens
`/app/team-invite?link=<token>` sees **Join <team>** and joins as a member with
the same billing and channel effects as an emailed invite; users already on
another team are told to leave it first. Team admins and owners also get a
settings (gear) menu beside **Copy link** with **Reset link** (the old link
stops working and a new one is copied) and **Turn off**, each behind a
confirmation. Anyone who may invite can copy the
link or create the first one. Below it, **Invite by email** sends invitations
as before. Existing agent accounts are still invited with
`team.invite(email, { agent: true })` (see [agent accounts](login.md#agent-accounts)); an agent account joins on an included seat, never billed, and Billing's seat summary leaves it out. Each email says what joining gives: **Pro is included** when joining
grants a Pro seat (an enterprise team, or one with a subscription), otherwise
**Free to join**. Examples: [desktop](media/team-invite-email/desktop.png) and
[mobile](media/team-invite-email/mobile.png).
After a person invite sends, the dialog's second step, **Let them know it's
coming**, lists the addresses and offers **Copy invite link** (creating the
first link when there is none) and **Done**. **Team → Members** also shows **Copy invite link** beside **Invite**,
and onboarding's team confirmation asks a creator who just invited teammates
to send them the link too.
A signed-out invitee who opens an emailed or link invite is sent to
`/app/login?redirect=/team-invite?…`; once signed in or signed up (including
desktop Google sign-in, whose `macro:///login` callback carries the redirect)
they return to the invite before onboarding, so they join first and onboarding
opens on the team. The invite page (`/app/team-invite`, signed out, signed in,
accept or decline, and its error states) uses the sign-in card's and
onboarding's surface, and sign-in holds that surface while the session
resolves and it leaves, so the whole path from the invite to the workspace
stays on one surface in light and dark. Returning from sign-in, the page
waits until the location shows the invite before it reads `id` or `link`.
Finishing onboarding after joining opens the default page, never the invite again: the
app shell sends a first-run user to onboarding with the page the split
router shows as `?next`, not Solid Router's location, which can still be the
invite; once the location shows that page, its query (a lifecycle email's
`?step`) is kept too.
Someone who opens the link of the team they're already on is told so instead
of being asked to join; the page reads their team itself first, so neither a
cached team nor a read another view started hides **Join Team**, and offline
it offers **Join Team**. Channel invites (`/channel-invite`) also open before onboarding. Other `?redirect=` deep links, such as meetings, return there after
sign-in, or after onboarding for a new account.
An unanswered invite gets up to two reminder emails, with subjects starting
**Reminder:**, 3 days after the last email and 4 days after that. Invites more
than 14 days old, already-members, and invites whose sender left the team get none.
**Pending invites** on **Team → Members** lists each invite with when it was
last sent, for owners and admins, who can **Resend**, copy the invite link,
or cancel it. Resend unlocks an hour after the last email, the email's rate
limit; re-inviting the address from **Invite** follows the same rule.

**Team → General** keeps each row's control beside its label while both fit;
in a narrower pane the control moves onto its own line under the label, as in
every settings row. **Default link sharing** shows its three options side by
side on a settings page at least 720px wide, and as a dropdown below that,
phones included.

#### Agent teammates

**Team → Members** has **+ Invite Human** (the people invite dialog) and,
behind `enable-agent-teammates` (on in dev) and the Macro computers rollout,
**+ Invite Agent** for owners and admins, beside **Copy invite link**; on a
narrow page the two invite buttons wrap, together, onto their own line. The
desktop settings sidebar lists **Invite agents** under **Invite your team** for
the same viewers. Members, and everyone while a flag is off or still loading,
see only the people invite. **Invite Human** and **Invite your team** open the
people invite dialog. **Invite Agent** and **Invite agents** open the agent
creator (`features/agent-creator`) as a DM with the agent being invited, in
the Agents view in the pane they were pressed in: a channel under a
temporary `agent-draft-` id kept only in that tab's memory while the creator
is open (dismissing it via **Close** (`X`), **Cancel**, Escape, clicking
outside its card, the sidebar row's X, leaving without Add, or a reload ends
it). The DM's header shows the agent's face and name as they
are typed (**New agent** until named), the Agents sidebar shows the same row
at the top of its **Agents** section, and the teammate sidebar sits beside it from the start with the face, role
and "Not added yet". Where the conversation will be, the agent's face and
name sit over one compact card: a step list (**Name**, **Face**, **Role**,
**Personality**, **Confirm**) with a **Close** (`X`) button, the current step,
and "Pay as it works", "Step n of 5", **Cancel** / **Back**, **Next** / **Add
agent**. The card is as tall as
its tallest step on every step, so the footer stays put; shorter steps sit at
the top.

**Name** asks only for the name, with the agent's face beside it (its
generated portrait, or the picture uploaded on **Face**).
**Next** (or Enter) with no name marks the field, says "Give your agent a
name to continue." and moves the caret there; a name over 64 characters is
marked at once.

**Face**, **Role** and **Personality** are work in progress until the native
creator replaces them: each heading carries a **Work in progress** badge, and
each step is optional. **Face** is the agents view's portrait picker: a
banner and a generated portrait (a two-tone gradient with eyes) in a
**Color** (six swatches; a random one to start) over a **Background**
(**Waves**, **Dunes**, **Orbit**), or a picture uploaded with the pencil.
**Next** on Face draws the portrait to a PNG and stores it as a static file
(**Next** shows **Saving…** meanwhile); Add sends that address as the
agent's `avatarUrl`, so mentions and messages show the same face (the server
takes only
`https://` pictures), with the look it was drawn from as `portrait`
(colour and background). Editing the face later from the teammate's sidebar
or DM header reopens on that look; an uploaded picture stores no look and is
kept until a colour or background is picked. The server refuses a
`portrait` sent without `avatarUrl` (400). If storing fails, Face stays with "Couldn't save its
picture.", **Try again** and **Continue without a picture** (the agent then
shows its initials). Once added, the agent's DM replaces the creator in the
same pane and keeps the draft's row in the Agents section until the
teammate's own row has the DM. **Role** is free text, sent as
`jobDescription`. **Personality** offers **Concise**, **Friendly** and
**Thorough**, each filling the field with a start to edit, sent as
`personality`. All three are stored on the agent; left empty, the agent asks
what to take on once it is online. Back keeps them.

**Confirm** shows the agent's face, name and role, its one **Computer** (from
`GET /team/computers/offer`), "4 vCPU · 8 GB · 100 GB", and
**Model usage** at "API prices, from your AI allowance". Computers are free,
so Confirm names no computer price and no card: nothing is charged when the
agent is added.

**Add agent** calls `POST /team_agents` (`jobDescription` and `personality`
empty) and, once the server answers, opens the agent's DM in the same pane;
no toast and no dialog. Refusals stay on Confirm with the name kept: no room (409 `no_room`),
and other refusals (a trial, an invite already in flight, a failed workspace). If
the agent was added but its DM didn't open,
Confirm says so, **Back** turns off, and **Add agent** opens that agent's DM
without adding another. A team that can't load shows "Couldn't load your
team." with **Try again**.

An empty DM with an agent teammate that is not running yet shows its setup
in the middle (`useTeamAgentDm` `Setup`) instead of the banner above the composer:
**Setting up <name>** with the computer's stages (**Creating the computer**, **Starting up**, **Connecting to Macro**) and
**Load agent brain**; the header chip reads **Setting up**. When the agent reports
itself running the panel and chip go and its hello is the DM's first message.
A failed setup shows "<name> didn't
start on its computer" with the stage that failed, from the server's failure
kind (`ComputerStatus.failure`): the computer's own stage when it couldn't be
created or started, or, when the computer came up and connected but the agent
never reported online (`agent_not_started`), every computer stage done and
**Load agent brain** failed with "Its computer is set up and connected." Then
**Retry** (the computer's own retry) and **Remove agent**. Actions are for owners and
admins. Once the DM has messages the banner above the composer says the same.

Wherever an agent teammate's name carries the Agent tag (its Members row,
its messages, its Work heading, the phone member card), the tag says whose
it is: **<Owner>'s Agent**, the first name of the person who added it, or of
the team's owner when that person isn't known or has left the team (`useAgentOwnerId`, `AgentTag`
with a `userId`). A long name is cut, with the whole tag on hover. Bots and
accounts that aren't one of the team's agents keep the plain **Agent** tag.

The new agent appears in **Team → Members** as its own row (name, **Agent**
tag) with a status on the summary line where a person's role and plan are: **Setting up** with a spinner while its
computer provisions, with the computer's setup step under it (**Creating the
computer**, **Starting up**, **Connecting to Macro**), then **Starting**
(spinner; the computer is up and the agent hasn't reported online yet), then
**Running**, **Paused**, **Not responding** (its computer stopped answering
after setup, or crashed and is restarting; it comes back by itself),
**Needs attention** or **Released**. A failed
computer's row offers owners and admins **Retry**, the computer's own retry,
so it never buys a second computer. Owners and admins pick a voice later from
the row's ⋯ (**Change voice**), which also holds **Remove agent**: **Save voice** calls
`PUT /team_agents/{agent}/voice`, which commits `config/voice.json` in the
agent's repository and applies from its next call; a failed save keeps the
pick for retry.

The person who invited an agent (the team agent's `created_by`) also finds
**Connections** in its ⋯ (a sheet item on touch), which opens **Connections
for <name>**: the apps and servers it uses as itself. It lists what the agent
holds (`GET /teammates/{agent}/connectors`, the same rows and statuses as
`/connectors`), each with a switch while it is connected or off, **Connect**
or **Sign in** while it needs a sign-in, and an X that removes it after a
confirmation (removal revokes the grant). **Connect an app** searches the
catalog for apps it doesn't hold, and **Add a server** takes a name and URL.
The viewer signs in to the vendor for the agent, with any account they choose.
Anyone else gets 404 from these routes and never sees the item.

When the agent itself first reports online (not when its computer connects),
its inviter (the team agent's `created_by`) gets the `computer_setup`
notification with the agent's `agent { userId, name }`, and a failed first
setup the same with the reason. Neither shows an in-app toast: the agent's DM
already shows its setup, its hello and a failure's **Retry**. The
notification still lists in the inbox; clicking it opens the DM (ready) or
**Team → Members** (failed). The notification and the end of adding an agent
open the agent's real DM, created if it doesn't exist yet
(`openTeamAgentDirectMessage`, `POST /channels/get_or_create_dm`), because
the agent says hi first; a person's DM would wait for the viewer's first
message (see [Empty direct messages](channels.md#empty-direct-messages)). If it
can't be opened, a "Couldn't open the conversation. Try again." toast says so,
and the creator offers **Add agent** again to open it, without adding twice.
The agent flow has no **Chat with <agent>**; that stays in
the computer purchase flow. An agent teammate runs on Macro's model access
through the harness gateway, so it has no Claude sign-in: its row and notices
offer none, and the harness's Claude routes (`claude-sign-in`, `-complete`,
`claude-sign-out`, `claude-mode`) refuse its computer with 400.

A DM with an agent teammate that isn't running says so in its header (a
short chip) and above the composer; messages still send, except to a removed
one. **Setting up** (also
while the agent is **Starting**): "<name>
is still being set up. It'll answer once it's ready."; a failed setup:
"<name> isn't running: setup failed." with **Retry** for owners and admins.
A powered-off computer, or one that is **Not responding**: "<name> isn't
running: its computer is offline."; a released one: "<name> isn't running
right now."; a removed one (its account deactivated: the name data's
`status` is `deactivated`): a **Removed** chip, and in place of the composer
"<name> was removed from the team. You can still read this conversation."
(the DM is read only, in Chat's detail, the channel split and the Agents
view's DM pane alike). The other states come from
the team's agents, the same source as the Members row, so every member sees the same banner.

Owners and admins remove an agent with **Remove agent** in its Members row's
⋯, the ⋯ at the top of the teammate sidebar's head beside its DM, its row's ⋯
in the Agents sidebar (shown on hover or focus, always on touch), or a failed
setup's **Remove agent**, each with the same destructive confirmation
(`features/settings/views/remove-team-agent.tsx`), **Remove <name>?** ("Its computer, mailbox and workspace are
deleted, and its connected apps are disconnected. What it shared stays. This
can't be undone."), with **Cancel** and
**Remove**; removing releases its computer, revokes its connections, deletes
its mailbox and repo, and deactivates its account, so what it shared stays.

An agent teammate is reached only by DM or in channels, like any member: its
computer's runtime (`team_agent_user_id` on `/harnesses`) never appears in
**Where it runs**, the Agents page or composer roster, the machine strips,
Settings → Runtimes, or teammates' machines; its computer setup offers no
**Chat with <agent>** or **Add another agent**; and the API refuses saving an agent or
opening a session on it (409). The DM banner still reads it
from the full `/harnesses` list. On phones the creator is a page under the
header (the floating New button stands down while it shows), the confirmations
are sheets and rows stay touch rows.

Under **Team → Members** (**Invite settings**), owners/admins can turn
**Auto-join on domain** off and can restrict invitations to admins with
**Members can invite**. These controls still apply.
To verify the membership flow, use a local free team with five members: invite
and accept a sixth member, then sign up another user on its enabled auto-join
domain. Both should appear in the team's member list and configured auto-join
channels without an upgrade prompt. Repeat with auto-join disabled to verify a
same-domain signup is not added automatically.

### Team subscription breakdown

On the existing **Billing** page, billing admins with an active provider
subscription see **Subscription breakdown** below their plan. It shows actual
paid **Human seats** and any other provider subscription items. Computers are
free and have no rows; a Stripe item left from a computer bought before they
were free shows as an ordinary subscription item until an operator removes it.

**Total per month/year** uses the current subscription interval and currency.
Amounts use that currency's minor-unit precision, including zero-decimal currencies.
**Next invoice** uses the provider's upcoming amount due and invoice date;
proration or credits can make it differ from the subscription total. There
are no estimated taxes or invented add-ons. Without an active subscription,
or without billing access, the existing plan UI remains; no invoice or
currency amount is fabricated. On a phone the rows wrap within the existing
Settings card, and the page scrolls vertically.

### Navigation

On phones, **More views → Settings** opens an inset glass sheet over the current
page. The main page has a profile shortcut and the same grouped Personal, Team, Blocks, Workspace,
and Developer sections as desktop, plus enabled admin settings. Search finds
individual settings; selecting a result opens its page and reveals the section. Tap a row to open that settings
page inside the sheet; **Back to settings** returns to the grouped list at its
previous scroll position. `API Keys` is desktop-only and has no row here; `Account Managers` has one, so
access can be revoked from a phone.
**Close settings** at the top right, Escape, an
outside tap, or a downward swipe dismisses the sheet. A tap that dismisses a
menu opened inside the sheet leaves the sheet itself open. Tapping controls in a
dialog opened from Settings also keeps the current settings page behind it. Opening Settings again
starts at the main page; explicit links (for example Account) open their
section directly. Existing settings URLs open the requested section in the sheet
and restore the underlying app route. The header stays visible while forms
scroll, including with the keyboard open. On desktop, Settings is an ordinary
split view: the rail's gear button (or `Ctrl ;`) opens it in the active split
like any other rail item, and Shift-click opens it in a new split.
`/app/settings/<tab>` opens it as the only split with the app rail still
visible, and `/app/home/~/settings/<tab>` places it beside Home. Its inner
sidebar matches Email and Tasks: a **Settings** title bar, a rounded
**Search settings** field, a team action at the top of the list (hidden while
searching): **Invite your team** with its icon and label in a soft pink-to-indigo gradient (opens the invite dialog;
hidden for members when the team limits invites to admins), then, for owners
and admins with agent teammates and Macro computers on, **Invite agents** in
the same style (opens the agent creator), or, with no team,
**Create a team** (opens the create-team dialog), then the grouped section
pills. Above 720px, **Hide navigation** beside the title collapses the sidebar;
**Show navigation** restores it. Wide touch panes always dock the sidebar left
of the page, with no collapse control and no section pills. Below 720px the
sidebar becomes an overlay that starts closed; narrow touch panes switch
sections from pills at the top, led by **Show navigation**. `Cmd .` also
toggles navigation. Choosing a section or search result closes the narrow
navigation overlay so the selected page is ready to use; docked navigation
stays open. Escape closes a
settings split that shares the layout, or steps back to the previous view when
it is the only split (Home when there is none). Leave settings by picking any
other rail item; there is no separate back or fullscreen control.

Settings cards use the email composer's raised surface (`SettingsSurface`) with
subtle row separators: a fine beveled edge and small ambient shadow on desktop,
the composer card on touch. Section headings sit above the cards, with
more space between major sections and compact spacing within each group.
Controls share rounded shapes. Nested rows share one surface instead of adding
another box or shadow; never hand-build a flat card.
The compact sidebar uses the shared workspace width.

When a newer version is ready, an **Update available** button (a download icon
in a subtle accent circle that a glowing comet periodically circles) appears in
the sidebar rail above the Downloads (in a browser) and settings icons. Its
popover (a title, a short description, and one action) opens by itself once
per update until dismissed (click outside or Escape); the button stays until
the update is applied. Its wording and action depend on the update: **New version available**
/ **Reload** for a newer web build, and **Desktop app update ready** /
**Restart and update** for a native desktop update. A web bundle the desktop
app downloaded offers nothing there: it applies by itself while the window
is in the background or after a minute without input, once nothing a reload
would lose is in progress, and the reloaded app says so in a toast. When part of the app fails
to load because a newer web build replaced it, the same button appears and its
popover opens again (even if dismissed) with **Reload**; there is no blocking
alert. Touch layouts have no rail, so a newer web build shows a **Reload** toast
there instead.

On desktop release builds, **Desktop App → Updates → Desktop app update** shows native update
progress, with **Restart to update** once an update is ready. While preparing to restart, the popover can't be dismissed and its
action is disabled. Restart waits for pending canvas/PDF saves and
local persistence; active calls, uploads, and imports must finish first. It also
waits up to 10 seconds for the deployed web bundle to download, so the new
version can open on it instead of asking for another restart; if the download
takes longer or a check is already queued, it restarts without it and the new
version downloads and applies it by itself. A ready
update also installs on normal app quit. Closing a window only triggers
installation if it exits the app. Browser, mobile, and development builds do not
show this native updater row.

If installing fails, **Restart and update** reopens Macro on the version it
had; a failed install on quit leaves the app closed. The next launch says the
last update couldn't be installed, in the popover (**Couldn't install the
desktop app update**) and on the Desktop App settings page. While the saved
download is checked again, or downloaded again if it is gone, the action reads
**Downloading…** and is disabled (the popover can still be dismissed); then the
popover opens again with **Try again**, which restarts to install it.

Below Profile, **Account** shows a card naming the current plan (**Free plan**,
**Pro plan**, or **Max plan**; **Loading plan…** until the billing summary
arrives). Clicking it opens **Billing** settings.

Below the plan card, a **Log out** card signs out. Under it, outside any card,
**Delete account** opens a two-step dialog: an irreversibility warning with
optional feedback (and a **Log out instead** link), then a final step whose
**Hold to delete my account** button deletes only after it is held for 5
seconds (pointer, or Space/Enter); releasing early cancels.

Left nav (feature and platform gates still apply):

- **Personal**: Account, Appearance, Notifications, Keyboard shortcuts, Usage, Billing, Downloads, then the native app page (**iOS App**, **Android App** or **Desktop App**) inside the native apps.
- **Team · <team name>** (just **Team** without a team): General (name, slug,
  GitHub autolink, default link sharing, Delete Team), Members (member list,
  roles and seat plans, **Invite**, pending invites, auto-join and
  members-can-invite). Without a team only General shows, with pending
  invitations or **Create Team**. Search finds these by `invite`, `members`,
  `teammates`, and similar terms; results name their group, e.g.
  **Team · Members**. The team Slack export import and the GitHub App live in
  Integrations; `/app/settings/team-connections` opens Integrations.
- **Blocks**: Email, Calendar, Agents, CRM. On touch devices, where the Agents
  sidebar can be collapsed, **Routines** (`/app/settings/routines`) follows Agents.
- **Workspace**: Tags, Integrations (email, accounts, team Slack export, AI apps and agent tools).
- **Developer**: Machines, MCP server, API Keys, Account Managers, Bots.

**Downloads** (`/app/settings/downloads`; in a browser the old
`/app/settings/mobile-app` and `/app/settings/desktop-app` links land on it)
gets Macro onto other devices. In a desktop browser its **Desktop app (Alpha)** section offers
**Download for Apple silicon**, **Download for Intel** and **Download for Linux**: the one for the browser's
computer is primary and listed first, with that installer's system
requirement under the row. On a Mac the two Mac installers sit side by side:
the one Chromium's architecture hint names is primary, and otherwise Apple
silicon is, with "Not sure? Apple menu → About This Mac shows your chip." under
the row. Off a Mac the Mac buttons read **Download for Mac (Apple silicon)**
and **Download for Mac (Intel)**; on a computer with no installer (Windows,
ChromeOS) all three are secondary under "Available for macOS and Linux." The links are the
website's stable installer links, `https://macro.com/download/mac`,
`/download/mac-intel` and `/download/linux` (the same ones as the marketing
`/download` page), which redirect to the current release's installers. The
Intel installer is offered only while `apps/marketing/seo/download-redirects.json`
has `/download/mac-intel`; without it a Mac gets one **Download for macOS**.
A click sends the PostHog event `desktop_download_clicked` with `platform`
(`macos`, `macos-intel` or `linux`) and `source: 'app_settings'`. Its
**Mobile app** section has an **iPhone** / **Android** switch for the App
Store or Google Play QR code, with **Copy link** for that store's URL. Inside
the desktop app the page shows only the Mobile app section. Phones, tablets and
the iOS and Android apps have no Downloads page.

The native app page (`/app/settings/app`; inside the native apps the old
`/app/settings/mobile-app` and `/app/settings/desktop-app` links land on it)
is titled for the app: **iOS App**, **Android App** or **Desktop App**. The
browser has no such page. **About** lists **Version** (the installed release),
**Build** (the native build number), **Build date** (when the installed binary
was built) and **Bundle date** (when the downloaded web bundle was built, or
**Built into the app** while the bundled one runs). **Updates** holds one row
with a read-only status and the one action that applies now; there are no
update preferences. In the iOS and Android apps it is **App update**, the
over-the-air bundle: **Check for updates**, **Retry**, **Download**,
**Download anyway** (off Wi-Fi), **Update** or **Reload**. In the desktop app
it is **Desktop app update** (above), shown only on release builds. The PostHog
flag `disable-auto-update-ui` hides **Bundle date** and the mobile **Updates**
section.

The sidebar rail's **Downloads** button (a plain download glyph drawn like Help
and Settings, unlike the update button's accent badge) opens this page; Shift-click
opens it in a new split. It shows wherever the page exists, except in the
desktop app, which is already installed and keeps the page in Settings only.

Search checks individual setting titles and keywords, tolerates common typos,
and shows the parent page below each control result. Selecting a result opens
that page, scrolls to its section or row, and briefly highlights it. Each
built-in integration is a result that highlights its Integrations row. Every
row of Settings → Calendar is a result, found by its English words in any
interface language, its row carrying an English `target` because its label is
translated; its time zone rows and Team sharing are listed only while their flags
are on. Try `singature`, `email digest`, `calendar color`, `time zone`, `busy`,
`granola`, or `cursor`. Arrow Down from search
focuses the first result; Tab moves through controls normally. Escape in the
search field clears the query. Clearing search restores the grouped navigation. Keyboard shortcuts are listed
by category with the action on the left and keys on the right; expand **Keyboard
preview** for the visual key map.
Appearance starts with visual **System**, **Light**, and **Dark** mode choices.
The previews use the saved themes; System follows the device and exposes both
per-mode theme selectors. Light or Dark shows its own theme selector. Each selector
retains theme search, editing, copying, custom theme creation, and importing
themes from the clipboard. The pencil beside a theme pill opens the inline theme
editor under that row: a custom theme is edited in place, a default theme opens
as a `<name> copy` fork.

The default Macro Dark theme uses a neutral `#0E0E0E` outer background and
`#121212` inset content panels. The app rail follows the outer background;
text and accent colors retain their existing palette.

Macro Light uses `#F5F5F5` outside `#FCFCFC` content panels, white controls,
`#E4E4E4` frame borders, and `#EDEDED` button borders. Its controls use
`#2E2E2E` ink. Macro Light and Macro Dark share the same muted blue accent
(`oklch(0.7 0.12 250deg)`); light mode does not switch the accent to orange.

The theme editor's **Status** section exposes **Priority Urgent** separately
from **Warning**. It defaults to the theme's orange palette color; changing it
recolors urgent-priority badges without changing in-progress task status.
The separate **Task statuses** section exposes a color for Not Started, In Progress,
In Review, Completed, and Canceled. Each color controls its task icons and matching
group-header tints without changing the global warning, success, or accent colors.

### Theme mentions

Agent replies can include clickable theme mentions that let users apply a theme
with one click. The format is:

```
<m-theme-mention>{"name":"Theme Name","data":{...theme object...}}</m-theme-mention>
```

The `data` field must be a valid ThemeV3 object with these required fields:
- `id`: a UUID string (generate a new one for each theme)
- `name`: the display name
- `version`: must be `3`
- `mode`: `"light"` or `"dark"`
- `colorTokens`: an object with OKLCH color values for these required tokens:
  `surface-0` through `surface-4`, `content-0` through `content-4`, `edge`,
  `edge-muted`, `accent`, and the palette colors (`red`, `orange`, `amber`,
  `yellow`, `lime`, `green`, `teal`, `cyan`, `blue`, `violet`, `purple`, `pink`).

Example of a complete theme mention:
```
<m-theme-mention>{"name":"Ocean Dark","data":{"id":"a1b2c3d4-e5f6-7890-abcd-ef1234567890","name":"Ocean Dark","version":3,"mode":"dark","colorTokens":{"surface-0":"oklch(0.15 0.02 230)","surface-1":"oklch(0.18 0.02 230)","surface-2":"oklch(0.21 0.02 230)","surface-3":"oklch(0.24 0.02 230)","surface-4":"oklch(0.27 0.02 230)","content-0":"oklch(0.95 0.01 230)","content-1":"oklch(0.85 0.01 230)","content-2":"oklch(0.70 0.01 230)","content-3":"oklch(0.55 0.01 230)","content-4":"oklch(0.40 0.01 230)","edge":"oklch(0.35 0.02 230)","edge-muted":"oklch(0.25 0.02 230)","accent":"oklch(0.65 0.15 220)","red":"oklch(0.65 0.2 25)","orange":"oklch(0.7 0.18 50)","amber":"oklch(0.75 0.16 75)","yellow":"oklch(0.85 0.15 95)","lime":"oklch(0.8 0.18 125)","green":"oklch(0.7 0.17 145)","teal":"oklch(0.7 0.12 175)","cyan":"oklch(0.75 0.12 200)","blue":"oklch(0.65 0.15 230)","violet":"oklch(0.6 0.18 280)","purple":"oklch(0.6 0.2 300)","pink":"oklch(0.7 0.18 340)"}}}</m-theme-mention>
```

When clicked, the theme is added to the user's custom themes (if not already
present) and immediately applied, then Settings opens to Appearance. The theme
chip renders inline with the theme's color swatches beside the name.

### Importing themes

**Import from clipboard** in the theme dropdown reads a theme JSON from the
clipboard. Valid ThemeV3 (or legacy ThemeV2) JSON is imported as a custom theme
and applied immediately. Copy a theme with the clipboard button beside any
theme pill, then import it on another device or share it in a message for
others to copy and import.

Appearance ends with **Language**. On a team, **Team language** sets the default
interface language for every member; only admins and owners can change it, and
others see it disabled with an explanation. It starts at **Automatic (each
person's browser language)**. **Your language** starts at **Use team language
(…)**, or **Automatic (…)** naming the browser's language when the team has none
or there is no team, and overrides the team language for the signed-in person
only; without a team it is the only dropdown. A browser language the app isn't
offered in falls back to English. Menus, navigation, the command and
create menus, and settings navigation switch language as soon as the setting
saves; page contents and user data stay as written. The choice is remembered on
the device, so the next launch starts in the same language. Once that resolved
language has loaded, PostHog stores it on the person as `interface_language`
(a tag such as `en` or `zh-Hans`). A usage pie is a Trends insight on
`$pageview`, unique users, broken down by the person property
`interface_language`.

Existing settings URLs remain valid; `connections` still opens Integrations,
`agent-connections` aliases Integrations, and `harness` aliases Machines (tab id `Harness`, slug `runtimes`).

`Usage` appears directly above Billing, including for Free accounts. The
usage-limit dialog's
**Monthly limit** meter displays a percentage using the backend's current-period
usage and allowance. Clicking the info button explains AI agent chat and AI document
editing; hovering it shows no tooltip. The ordinary close buttons in the usage
explanation, credit purchase, and Auto-Reload dialogs also have no hover hints. **Usage Credits** shows the dollar balance and `Add more`, which opens
**Need more usage?** with `$25` / `$50` / `$100` / `Other`. **Buy $25 in
credits** charges the card on file right away (no Stripe Checkout redirect),
shows an `Added $25 in credits.` toast, and reports a declined card inline;
unsupported custom amounts are disabled. Without a card on file, or with a card
that needs 3-D Secure, the payer is sent to Stripe Checkout for the same pack
instead, and a team member is asked to have the owner add or update the card. Free accounts see `View plans` instead
of purchase or reload controls. Paid team members who are not the payer see the
shared balance with `Add more`, described as “Shared team balance. You can add
$X more this month, within your team's $Y limit.” Their purchases charge the
team owner's card and are capped by the team's monthly credit limit: the owner's
Auto-Reload monthly limit, or the plan default ($200 Pro, $1,000 Max) when the
owner set none. Packs over what is left are refused, and `Add more` is disabled
once no pack fits. Members never see the automatic reload row.
Team owners who pay for their team's seats manage the shared credit balance and
automatic reload here in Usage, including purchases, balance thresholds, the
monthly reload cap, and payment methods. Team payers see **Team Usage
Credits**, “Credits are shared by your entire team.” and **Shared team balance**.
The purchase and auto-reload dialogs also identify the team-wide credit balance.
Team settings manages seats. Included
usage remains per seat: the owner's Monthly limit meter describes their own
usage, not the sum of the team's allowances. Team payers with a finite
allowance see “This is your personal monthly usage limit.” beneath the meter.
Unlimited enterprise plans show `Unlimited` and do not offer credit purchases
or automatic reload. The development paid-plan preview can still display
those controls, with purchases disabled.

The **Automatic reload** switch opens **Auto-Reload** without toggling directly.
It contains Minimum balance (default `$5`), Target balance (default `$25`),
optional Maximum monthly spend (prefilled `$200` on Pro and `$1,000` on Max while
Auto-Reload is off; blank means no limit), a payment-method management link,
and the automatic-charge warning. The dialog saves for paid payers:
`Turn on auto-reload` enables automatic credit purchases with those thresholds,
`Save` updates them while on, and `Turn off` disables automatic reload. The monthly
limit caps reload purchases per UTC calendar month. The **Automatic reload**
switch reflects the saved state and is the billing opt-in indicator. Paid team
members who are not the payer see
`Only the account that pays for this plan can change automatic reload.` and
cannot save. After a failed automatic reload the Usage row shows
`Paused — payment failed` while preserving the enabled setting. The dialog shows `Your last
automatic reload could not be charged. Update your payment method, then save to
try again.`; saving retries. Extra usage is funded entirely by prepaid credits.
If the reload budget runs out or payment fails, uncovered usage cannot trigger a
direct usage charge; with quota enforcement enabled, exhausted credits and
allowance block further AI requests. Historical direct-charge invoices are still
recognized by webhooks, but settlement never creates or retries them. Local
**Developer tools** offer
`Preview Free plan` and `Preview paid plan` to display either Usage page with
sample usage, regardless of the signed-in account's tier.
`Open Free usage-limit dialog` and `Open paid usage-limit dialog` open the
corresponding exhausted-usage prompt directly. The previews also work before
the usage summary loads or when it fails. The paid-plan preview allows
testing Auto-Reload settings. Purchases and payment management are disabled during any
preview; `Reset preview` restores server data and closes the usage-limit dialog.
`Preview production before Oct 8` shows the October 8 announcement and disables
Usage controls, including usage-limit dialogs. Dev tools remain interactive:
Free and paid previews can be combined with this state, and `Reset preview`
restores the normal dev view.

Local **Developer tools → Open Billing Lab** opens `/billing-lab.html`, a
standalone simulator with no login or billing API calls. Its 26 presets include
Max with a pending Pro downgrade, exhausted allowances, credits, payment
failures, team roles, loading, and errors. Select **Max → Pro at renewal**
to start with a scheduled downgrade, and choose **Advance to
renewal**: Max stays active until renewal, then Pro becomes active and included
usage resets. Billing displays the scheduled downgrade and effective date;
**Keep Max plan** cancels it and preserves the active plan and usage. The
timeline also offers **Cancel scheduled change**. Purchases open a simulated checkout with explicit completion;
**Fail the next billing request** enables error and retry checks. Scenario links
restore the preset, not edits. **Monthly reload limit reached** opens Usage with
a notice banner: **Monthly auto-reload $50 limit reached**, with **resets Nov 1**
on the right. **Adjust limit** opens Auto-Reload; **Add credits** opens credit purchase.
Manual credits do not count toward the monthly reload cap, which resets at the
UTC month boundary. Live Usage shows this same banner from the API's monthly
reload commitments and reset date, including when remaining cap room is below
the minimum reload charge. Paid/pending reloads and failed invoices that can
still collect count toward the cap. Older backends without these facts show no notice.
The **Teams** scenario group opens Usage directly. **Mixed-plan team owner**
previews shared credits and enabled reload for one Max and three Pro seats;
**Team credits exhausted**, **Team reload paused**, and **Team monthly reload
limit** exercise the owner's purchase, payment-recovery, and cap controls through
the same Usage dialogs. Credit purchases add to the shared balance, while the
included-usage meter remains scoped to the viewer's own seat. **Team-paid Max
member** previews the notice-only member view, and **Free team member** the
free team's note. A team owner's scenarios add a **Team settings** preview:
the real Members rows and ⋯ menus over the lab's roster. **Team owner changing
seats** opens on it: raising a seat asks to confirm, then applies at once with
the prorated charge in the event history, lowering one shows **<plan> at
renewal** until **Advance to renewal**, and **Remove from team** credits the
unused time; Billing's seat description follows the roster. **Team on a Pro
trial** (four Pro seats) shows the trial-ending warning from a raised seat in
Team settings and from Business or Max in Billing; **Pro trial, upgrading**
shows the solo one. **Joining a team with Pro** opens the invite
page; **Join Team** shows the join warning. The simulator does not meter
other members' activity or perform automatic charges.
See [Billing Lab setup and boundaries](../../apps/web/src/features/billing-lab/README.md).

`Billing` shows the current plan and `Manage`. Free users see separate Pro
(`Get Pro`) and Max (`Get Max`) cards, side by side when the panel is wide enough
and stacked on narrow panels. The Pro card shows `Free for one month!` only after
`GET /user/stripe/trial_eligibility` confirms eligibility. Eligible customers get
the server-validated 30-day first-subscription trial; returning customers see
paid terms and `Get Pro` opens ordinary paid checkout. Eligibility loading
disables Pro checkout without showing a trial offer; a failed lookup adds
`Try again`. Checkout revalidates eligibility, and a stale trial offer reports
the server rejection rather than silently switching to an immediate charge.
Returning to the tab or reconnecting refreshes the offer. Accounts with an
existing recoverable subscription see `Manage` and payment-management guidance
instead of new checkout cards, even when their access is Free. A failed background
eligibility refresh preserves known subscription management but hides trial
claims. Management remains available if team lookup fails; plan changes wait for
team data. Checkout rejection clears the offer until eligibility refreshes. Retries reuse the
same open offer; changing plans invalidates the old link first. Competing tabs
can show a retryable checkout conflict without creating two payable sessions.
Reference captures from the isolated billing fixture: [returning customer](media/billing/returning-customer.png)
and [subscription recovery](media/billing/subscription-recovery.png). These show
phone-width layouts; payment-provider interactions are covered separately.

`Get Business` and `Get Max` keep standard paid terms and never offer a trial. A
Pro trial (`trialEnd` in `GET /user/stripe/subscription_status`) that upgrades
to Business or Max ends at once and is charged today; the card says `Ends your
free trial: charged today at full price.` (a team owner's: `Ends the team's free
trial: every seat is charged today at full price.`), and choosing it first asks
to confirm in **Upgrading ends your free trial** (a team owner's: **This ends
the team's free trial**). A paid upgrade stays prorated for the rest of the
period and asks nothing. Before a first purchase, Business ($80/mo) and Max ($200/mo)
cards display the annual rate with the monthly rate noted (`$90 monthly` /
`$220 monthly`), and clicking `Get Business` or `Get Max` opens a compact
billing-cycle dialog (centered modal on desktop, bottom drawer on mobile) to
choose Annual (default) or Monthly before Stripe Checkout; Pro is $40 monthly
and skips the dialog. After purchase, cards price at the subscription's own
interval, and an annual subscription offers no Pro card. Each paid card names
its service (`Self-serve` for Pro, `White-glove onboarding` for Business and
Max). Prices read `/ month` for solo users and `per seat / month` for team
accounts, with `, billed annually` on annual prices. A free team's owner
reads `Upgrades your whole team: one seat for each member.` under each card:
checkout buys a seat per member (agent teammates excluded), and once it
completes every member is on that plan. Each card puts its button
beside the price when wide enough and below the price when narrow. Free lists 2
connected email accounts; Pro and Max list unlimited connected email accounts.
Each card lists its active routine limit: 10 on Free, 1,000 on Pro, 3,000 on
Business, and 10,000 on Max. Pro users see Business and Max cards
(`Upgrade to Business`, `Upgrade to Max`), Business users a Max card, and Max
users keep their current plan; a card for a cheaper plan reads `Switch to …`. Cards appear only for users who can
manage their subscription. Only a team's owner sees plan options: a member
who isn't the owner sees none, even one still paying for a plan of their own
(they keep `Manage`), and the server refuses their checkout (409). A free
team's member reads `Your team is on the free plan. Only the team owner can
upgrade, and the upgrade covers every member.` On a team, a plan change moves
only the viewer's own seat. Business lists "3x more AI usage than Pro" and its security, billing
and onboarding benefits; Max lists "10x more AI usage than Pro". Usage controls live in Usage.
The upgrade modal and Billing use the same plan cards and benefits, including
the same flag-gated AI usage label and responsive card layout. The modal offers
Pro, Business and Max to Free accounts, Business and Max to Pro accounts, Max
to Business accounts, and no upgrade cards to Max accounts. Cards in the modal show benefits without purchase buttons. The footer’s
`Manage plan` closes the modal and opens Billing settings, where checkout and
plan changes take place. Team-paid members see a message
to contact their team owner. Plan options wait for the billing summary and team
lookup; failed lookups show `Try again` rather than guessed upgrade options.

On a local HMR dev server, `Preview billing & paywall` opens an opt-in preview in
Billing. Choose Solo, a team-paid member, a self-paying member, or a team owner,
and Free, Pro, Business, or Max. `Permissions, loading, and feature states` exposes the
billing summary status, billing permission, active/trialing license, Pro trial
eligibility, AI usage flag, and pending plan actions. The preview uses the real Billing UI with local
fixtures; checkout, plan changes, Manage, and Team settings only show preview
status messages. `Preview paywall` opens the same modal for the selected state,
without developer controls inside it. Dismissing the modal returns to Billing
with the selection preserved. `Manage plan` returns to the selected Billing preview.
`Reset preview` restores Solo/Free; `Exit preview` restores
the signed-in account. State is not persisted and resets on leaving Billing.
These controls are excluded from deployed builds, including dev.macro.com.

Billing shows the current billing period end and any scheduled downgrade date.
The current plan stays active until renewal; **Keep <plan> plan** cancels a
pending downgrade without resetting usage. Failed renewal-detail reads offer **Try again**.
Team members who cannot manage billing see the notice without its action.

`Team → Members` (`/app/settings/team-members`; every row, owner, admin,
member or agent, is the picture, name, email, one summary line (role, then the
seat's plan on a paid team) and a ⋯ holding what the viewer can change: a menu
on desktop and a sheet on touch, like Machines. Admins/owners move a seat
between Pro, Business and Max under the ⋯'s **Plan**, each described by its AI
usage; upgrades are immediate and prorated, except the first Business or Max
seat on a trialing team, which ends the trial and bills a new cycle today.
Choosing a higher plan first asks to confirm (**Move <name> to <plan>?**: the
team's card pays the prorated difference now, the seat's price from the next
renewal, and that moving it back down later waits for renewal unrefunded; on a
trialing team **This ends the team's free trial** instead); Cancel changes
nothing. Plan choices wait for the subscription status, which supplies the
renewal date and the trial.
Downgrades start at renewal, and the row's summary says **<plan> at renewal**
until then. An annual team has no Pro seats: members joining it start on Business.
**Keep <plan>** appears in the ⋯ only for a confirmed pending downgrade and cancels it;
failed scheduled-plan reads offer **Try again**, while teams without applicable
scheduled plans show no retry notice). CRM (for owners and admins while
`enable-crm-member-access-changes` is on, **Who can use CRM** first: each person's
CRM access switch, the same setting as their ⋯ in Members; individual email contribution, gated selective sharing rules with JSON,
count preview and history subpages, and team/personal domain exclusions;
a `Default stages for new pipelines` section independent of email contribution, read from
`GET /crm/stages`, with `Customize`, inline rename, reorder by drag handle or arrow
keys (up/down buttons on touch), delete (confirmed with `Delete`), `Add stage`, and
`Reset to defaults` (confirmed with `Reset`; closing either confirmation returns focus to its button, or after a
confirmed change to the next stage's delete, `Reset to defaults` or `Customize`),
editable by the role set as `edit_stages_role`; its edits change no existing pipeline and no company)

`Agents` unifies agent definitions and runtime configuration in one page, also used by the Agents workspace. Its first section, **Defaults** (behind `enable-conversation-defaults`; settings search finds it), has a Chat and a Code row, each with the composer's unified selector, so a row's default is either a model (Suggested, Recent or the agent's own models) or an agent: picking saves at once (`Default updated`), the row says where the agent runs (`Runs on <runtime>`) or why the default can't start, and **Reset** clears it. An unsaved row shows what a fresh account starts on and says new conversations use the last agent. See [AI chat](ai-chat.md) for how composers use it. Its `Agents` section lists team and private agents. `New agent` / `Edit <name>` open full-page forms grouped
Profile, Behavior, Runtime, Connections, Channels, Share. Connections is a radio pair:
`Use my connected apps` (default; the agent gets whatever the person running it has
connected) or `Specific apps`, which reveals a `Search connectors` box over the whole
Pipedream catalog (results are `option` rows; picking one adds it) and a row per picked app
with a connected / not-connected dot for the *current viewer* plus an inline `Connect`
that opens the Pipedream Connect flow inside the web page. Native apps open
consent in the system browser, which returns to the waiting app on its own after
authorization (**Return to Macro** is the fallback link). Unconnected picks never block
saving; each teammate connects their own account. An agent session that calls a picked
but unconnected app gets a tool result saying so, and the agent's reply renders a
`Connect <app>` chip that opens Agents → Connections for that app. The same page
is also available as Settings → Integrations.

The app catalog is the server's: one entry per integration, the same for
every user, each with the server's `availability` (`available` or
`unavailable`) and `notices`; the web decides nothing about sources or flags.
An integration nothing serves is left out of it, unless the user holds a
connection to it (then it is listed `unavailable`).
Servers added by URL stay. Settings → Integrations shows the Slack, Linear,
Notion and Granola rows only once connected, and lists the rest from that
catalog. Each catalog
and connected connector row carries the provider's own name and logo, and a
provider of several products (Google: Drive, Docs, Sheets; Microsoft: its
Microsoft 365 servers) lists them, from the connector's MCP servers, as the row's second
line and in the agent connections picker (connecting changes none of them, nor
the importer's name); catalog search finds an app by a product too ("drive",
"google drive", "gdrive"), and badges
for what it offers (`mcp`, `api`, or both, so "Notion API" reads `api`); GitHub and
servers added by URL keep `mcp`. Connecting opens
the connector's consent page in a tab, which returns to
`/app/connectors/callback`: the page finishes the connection, says
**Connected** (or that it wasn't made, with **Back to Integrations**), and the
waiting app picks it up.

Reference captures from an isolated browser fixture: [native waiting dialog](media/pipedream/native-waiting.png)
and [browser return page](media/pipedream/browser-return.png). The fixture uses
the real UI and iframe messaging with simulated provider consent and native IPC;
it does not exercise a real provider account or the operating system's app launch.

To change an agent's picture, open `Edit <name>`, choose an image with `Upload`,
wait for `Uploading…` to finish, then click `Save changes`. Images up to 16 MB
are uploaded to image storage; Save stays disabled during the upload. A failed
upload shows an error and keeps the previous picture so you can retry. Verify
the picture after reopening settings and after a page reload, then type `@` and
the agent's name in a channel to check its mention-menu picture. Team agents
available in all channels should refresh there without reloading the channel.

![Integrations overview with example connections](assets/settings-integrations.png)

Settings → Integrations is one searchable list
styled like the Drive and Tasks lists, spanning nearly the full settings page
width. Rows are separated by faint dividers and have Name (icon, name,
`native`, `mcp`, `api` or `mcp` and `api` badges, and a smaller, fainter second line on what it does in
Macro or which accounts are connected), Provider, Status, and the row's actions. There is one row per integration; custom MCP
servers come first, then integrations in use (connected, off, or needing
attention), then the rest, then the app catalog. The columns follow the list's
width, so the name keeps room in a split: below a 640px list Provider and
Status hide, and their pill and dot move beside the name. A name's badges
wrap under it whenever the name would otherwise show less than 6rem, or less
than its whole width when it is shorter.

When a connection the user holds carries an `outage` notice (its source is
degraded), the page opens with a warning notice above the search,
`role="status"`, showing the server's copy (or a default line about an
upstream issue with third party AI connections); it can't be dismissed there.
The same notice tops the Agents workspace's main pane (new conversation, agent
roster, routines), every agent session (in Agents, a split, or a Home preview)
and Home's new-chat pane, each with a **Dismiss** button. Dismissing hides every
dismissible copy in every open tab until the copy changes (localStorage
`macro:integrations-outage:dismissed`, keyed by the copy).

Connections held through a retired setup (Pipedream) are not listed anywhere.
Instead Integrations shows one collapsed card (`GET /connectors/previous`),
**You need to reauthenticate N apps**, its chevron on the right. Expanded, each
app that can be connected again has one **Reauthenticate** button (the normal
connect, in place); Gmail, Google Calendar and Outlook share one row with
**Open Settings → Email**, left out when that provider's mail already syncs;
apps Macro no longer offers follow, muted, as "No longer available in Macro".
**Dismiss** (expanded only, confirmed) deletes every old connection, so the card
never returns. An app leaves once it is connected again (its old connection is
deleted), and the card goes once nothing is left to do. The apps that can be
reauthenticated are also named in a second notice on Agents, sessions and Home
("Reauthenticate apps from your previous setup in Settings → Integrations: …"),
dismissible everywhere until the set of apps changes
(`macro:connections-reconnect:dismissed`). A listed connection that can't be
made again (nothing serves its app) is greyed as **Unavailable**, with only
**Disconnect**.

- **Gmail** and **Outlook**: one row each; connected accounts appear as the
  description. **Connect** (or **Add account** with multi-inbox) starts that
  provider's flow; Outlook checks availability first. **Manage** opens Email
  settings, where each inbox is managed.
- **GitHub**: one row for pull request reviews and status and agent tools.
  Its status is the server's (`app/github`), not the account link's; the link
  only adds the username and, when linked, **Configure GitHub App** to the
  menu beside **Agent tools** (the GitHub provider page) and **Disconnect**.
- **Slack**, **Linear**, **Notion**: agent tools, with **Connect**/**Manage**
  opening the provider page and **Import** beside it. Slack's Import opens the
  Slack export importer for team admins with archive import enabled, otherwise
  the connector import dialog.
- **Granola**, **Claude Code, Codex, and ChatGPT** (Macro MCP setup), and
  **Coding agents on your computer** (Claude Code, Codex, OpenCode, OpenClaw,
  Hermes; opens Machines within Integrations and follows the Machines
  availability gate; Back returns to Integrations).
- Installed catalog apps and custom MCP servers, with their More menus.
- The catalog: every app not yet held. An app Nango or Composio serves that
  Macro ships no icon for shows the logo that source lists, through the image
  proxy.
  Apps Macro can import from show **Import** beside **Connect**; a held app
  shows **Import** only when the server says its connection can be imported
  from (`importAvailable`).

The search filters every row by name and description and also searches
the catalog on the server, which finds an app by name, slug, any of its products,
the app and product together, or the product after the app's initial (`drive`,
`google drive`, `gdrive`, `docs` and `sheets` all find Google). **Add custom** sits beside it. Gmail, Google Calendar and Google
Sheets are hidden from the catalog because Macro syncs email and calendars
natively. LinkedIn never appears in the catalog or its search: the backend
hides it. Scrolling toward the end loads the next catalog page; a failed page
keeps loaded apps and offers Retry.
Every row's status is the server's (`GET /connectors`); the page computes
none. Who serves a connection or catalog app is the server's too (`source`:
`macro`, `nango`, `pipedream`, `composio`, `custom`; every
connection and catalog entry carries one). The list shows it in a **Provider**
column (beside the name on narrow screens) as a plain pill: **Macro** for
everything Macro runs (its own integrations and Macro Connect), the third
party's name (**Nango**, **Pipedream**, **Composio**), or **Custom** for a
server the user added by URL (Macro's built-in vendor servers read **Macro**). Hovering it explains it; a first **Connect** to a
third-party app first shows a **Connect <app>** dialog ("Managed by a third
party (…)") with **Continue**, and a featured app's page reads **Served by
<provider>** with that notice inline (a custom server's says the user added
it). Connect asks the server
how (`POST /connectors/{key}/connect`) and follows its answer: a consent page
in a new tab (system browser on native) or the embedded connect dialog, then
`POST /connectors/{key}/complete` records it. A server added by URL is listed
as a custom MCP server unless the server reports it as an app; existing native
Linear and Notion connections therefore appear among the custom servers, and
the Linear and Notion rows read Not connected. A server added by URL can count as
connected without a sign-in, so every server row offers **Sign in**, which
runs `POST /connectors/server/{id}/connect`: on the row while it is not
connected (it reads **Sign in required** when its grant is dead: a sign-in
that never finished, or an expired token with no refresh), in its menu
otherwise. An app with a row of its own
(Granola) is listed once, in that row. A held connection that no longer
counts (for example one through a provider the user is not on) reads
**Not connected** with **Connect**.
A featured row (GitHub, Slack, Linear, Notion, Granola) the user does not
hold follows its catalog entry like a catalog row: its Provider is the
entry's, an outage notice shows under it with Connect kept, and an
unavailable entry greys it with **Unavailable** (or **Temporarily
unavailable** when an outage notice says why) and no Connect. A featured app
the catalog has no entry for also reads **Unavailable**, with no provider and
no Connect.
Connecting GitHub anywhere (its row, the chat connect card, the import
dialog, the GitHub AI provider page) asks the server like any app. When
GitHub's connection is the GitHub account link (the same GitHub App), the
server answers with `/app/connect/github`, which starts the link and returns
to Integrations. A link needing reauthorization
reads as such, with **Reconnect** and, in its menu, **Disconnect** (needed to
link a different account); disconnecting GitHub (`DELETE /connectors/app/github`)
unlinks the account.
The Agents workspace opens this same Integrations page. The list includes featured providers, a searchable catalog,
and `Add Custom`. Slack is available in production and development from the
featured Slack provider. Connecting Slack here grants tool
access; channel import is a separate action where the user chooses channels.
Provider Back returns to the combined integrations overview; navigation
is local to each mounted Integrations page.

Macro agents and external AI clients using Macro's MCP server can run
`ImportNotionPage`, `ImportFromNotion`, `ImportFromLinear`, `ImportFromJira`,
`ImportFromAsana` (with `enable-asana-import` on), `ImportFromClickup` (with
`enable-clickup-import` on) and the shared import ledger tools against the user's
connections saved in Macro.
Verify a Notion import returns a document and a repeated import returns the
existing document. For Linear/Jira/Asana/ClickUp workspace imports, verify planning writes no
Macro tasks before approval, source-specific reviews show task/project totals,
and an approved import preserves task fields, comments, labels and relationships. These calls must not report that import tracking
is unavailable.
On hosts without Pipedream credentials, saved Pipedream accounts must not hide
native Notion, Linear, or Slack connections when selecting import tools.

Provider and custom-server More menus contain Disable, Reconnect, and Disconnect;
custom servers also offer Rename. Disabled grants show Enable. Unauthenticated
custom servers show Connect and Remove. Disconnect/Remove require confirmation.
Adding a custom MCP saves its name and URL; Connect on its row starts OAuth.
In chat and agent sessions, the agent can add one for the user with the
`ConnectMcpServer` tool: it must be a public `https` URL, the row appears here
unauthenticated, and the user still clicks Connect to sign in. Re-adding a URL
the user already has leaves that row and its sign-in unchanged.
The Add MCP Server dialog uses the same 24px padding above its title as on its sides.
Enabled custom servers are offered to the owner's agent sessions (Cursor, Claude,
Codex, macrod, in-memory) alongside connected apps, through the same session
egress path: the sandbox sees the server under its name and a URL key, never the
server's address or token. A disabled server is not offered. If a server's
connection has expired, its tool calls return a message telling the agent to
have the owner use Reconnect under Custom MCP; there is no `Connect` chip for
custom servers. Agents configured with a fixed app selection do not receive the
owner's custom servers.
An agent reply's `Connect <app>` chip still starts that app's connection flow.
Cursor stays in Agents → Machines with its API key, default model and default effort controls; it is not
featured or offered in the Connections catalog.
Open Settings with the rail's gear button or `Ctrl+;`; leave it by picking any other rail item.

`Agents` → `New agent` (or edit an existing agent) opens a full-page form. The
edit form offers `Delete agent` to the agent's creator, the team owner, and
team admins for team agents. Confirming removes it from channels and returns
to the agent list; Cancel keeps the edit form open. Other team members can edit
the agent but cannot delete it. The
`Instructions` field is a Lexical contenteditable textbox, not a textarea. It
supports Markdown headings, lists, emphasis, code, links, and the normal `@`
mention picker; select text to open the formatting menu. Saved instructions
retain mention identities using the shared editor's Markdown format and reopen
with their formatting intact. Enter adds a new paragraph; use `Create agent` or
`Save changes` to submit. The form also includes runtime selectors.
Under `In Macro`, an Anthropic or OpenAI model shows an optional
`<Provider> API key · Optional` row with `Add key`; the agent runs on Macro
usage without one. `Add key` reveals the write-only field (`Cancel` hides it
again); a saved key starts expanded with `Remove`. On plans without agent keys
the row only explains that keys are part of Premium and Max.
`Advanced` starts collapsed on desktop and mobile, showing only its heading,
summary, and `Show` action, without an empty card beneath it. `Show` reveals the
settings; `Hide` collapses them again and preserves the selected options.
Under `Advanced`, `Answering a mention` chooses between `Coding agent` (a
channel mention is answered with a magic chip that opens into the live session)
and `Chat agent` (the agent replies in the thread, like `@macro`). It is the
agent's own setting and always saved: a new form starts from the selected runtime
- Macro's in-memory runtime as chat, every other runtime as coding - and picking a
different runtime resets it to that default, but only the saved choice counts.
The model list is loaded live and independently for Macro Agent, connected Cursor, and every
registered macrod harness. The selected harness stays selected when the list refreshes.
A paired macrod connects on startup, so models can load before any agents are bound.
A harness can show `Loading models…`, an unsupported message, or
a retryable error without hiding the other harnesses. Editing preserves a saved model that
is no longer offered and labels it `saved, unavailable`. A macrod with no responding runtime
can remain loading until the 10-second discovery timeout; use Retry after reconnecting it.
New macrod sessions use the agent's saved model before sending the first prompt.
Changing that default applies to new sessions; existing sessions keep their selected model.
If the runtime rejects the saved model, the prompt fails instead of using a different model.

The `Machines` section shows built-in Macro, Cursor, and Codex configuration (under `Built-in machines`), followed by paired macrod machines. Codex's card appears only within the agents and Codex rollouts. On the desktop app only, a “This computer” card appears above the built-in machines: the bundled macrod daemon is set up from here with one click. `Set up` scans the machine for installed agents and names the one it will use (Claude Code first, then Codex, OpenCode, OpenClaw, Hermes); `Options` changes the agent, workspace folder, and a larger Full access choice labeled Suggested (unchecked until explicitly selected). `Set up <agent>` then walks a three-step checklist — Find an agent, Connect this computer (start, install the connector, link to the account; the pairing is approved automatically, no code is typed), Create your agent (a private `@<agent>` coding agent bound to this machine) — and ends on `@<agent> is ready` with `Start a session`, which opens the Agents composer in Auto with that agent as the usual coding agent. A failed step shows its error and `Try again`, which resumes at the failed step. When this computer's daemon is paired to another Macro account (it keeps the first pairing made on the computer, whoever is signed in), Create your agent fails at once with “This computer is connected to another Macro account. Sign in with that account to run agents here.” and no `Try again`. A desktop app that was never set up also shows a one-time “Run agents on this computer” prompt whose `Set up` runs the same flow in a dialog; closing the prompt sticks. Before this computer is paired, a dismissible “Run agents on this computer” invitation also appears above the Agents new-conversation and active-session inputs; its `Set up` runs the same flow in a dialog in place, and dismissal applies only to this user on this computer. The Machines settings tab stays available in the desktop app even if the newer Agents view is disabled. A running machine with no agent bound to it offers `Create agent`. The daemon runs with the user's interactive login-shell environment (variables exported from `.zshrc` and the like), so agents authenticate as they do in a terminal. The app then keeps the daemon up: it restarts after any unexpected exit (with backoff) and on every launch until the user presses `Stop`, and any re-pairing is approved from wherever the user is in the app, not only on this card. While running the card shows the bound agent and workspace with a `Stop` action; a stopped machine offers `Start`. The web app never shows this card. The “Bring your own agent” card sits above the Agents / Machines navigation and is visible on both sections. It rotates Claude Code, OpenCode, OpenClaw, and Hermes; reduced motion keeps a static name. Its `New machine` action opens the full-page pairing flow from either section: enter the code, look up the request, review the machine, name, sharing and permission bypass, then Approve and Done. On the desktop app with its bundled macrod, that page first shows **This computer**, the same one-click setup as the card, with no download or code, and `Close`. From the agent form's On your machine, the same page only connects this computer (Find an agent, Connect this computer; it makes no agent and offers no `Start a session`), ends on “This computer is connected”, and `Close` returns to the form with this computer selected as the agent's machine. In both, `Connect a different machine` switches to the install steps and the code, and `Set up this computer instead` switches back. The web app and desktop builds without the bundled daemon (or too old to have its commands) show the install steps directly. `Pending requests`, at the top and only while any wait, lists teammates' requests to use machines the viewer owns (`<person> requested to use <machine>`, with `Deny` and `Approve`) and the viewer's own requests on teammates' machines (`Your access: Requested`, whose `Requested` button cancels); the `Machines` entry in the settings sidebar and the phone settings sheet shows how many incoming requests wait. `Your machines` lists every machine the viewer owns, offline ones included. Each row shows a status dot before the name, then a meta line (`Private` or `Team machine`, the count of waiting access requests in accent ink, and the last connection), with `Share`, `Options`, `Rename` and `Remove` at the top right; on narrow rows the name wraps, the meta line sits under it and the actions get their own line. `Options` opens a small menu on desktop and a sheet on touch with one toggle, `Don't ask before acting` (the machine's permission bypass: turning it on asks for confirmation and applies from each session's next turn). Only the owner can change it; everyone else sees it disabled with its current value. The server enforces who may turn it on: only the machine's owner, signed in to the app, in this toggle or when approving the pairing. An agent's program, an API key or the SDK is refused with 403 (“Only the machine's owner, signed in to the Macro app, can turn on …”), and so is the owner of a team the machine is shared with (“Only this machine's owner can turn on …”), who can still rename or remove it. Anyone who manages the machine, programs included, may turn it off. A machine's name and this toggle are set only here, and its sharing through Share; macrod.toml holds only machine-local config, and macrod refuses a file that still sets `[identity]` or a credentials `scope`. Desktop setup's Full access choice turns the toggle on for the new machine. Back/Cancel returns to the machine list. Destructive removal still requires confirmation. Every paired machine has one person as its owner; its `Team machine` or `Private` label says whether every teammate is a user of it. Everyone else on the team can see it and holds a role: No Access, Read (sees what is on it but cannot run agents), or User (can run agents); non-coding agents bound to it are Residents. A resident answers only people who may run on its machine (its owner, people with the User role, and on a Team machine every teammate); anyone else who mentions or prompts it gets "You don't have access to <machine>, where this agent runs. Ask its owner for access." in reply, so an owner who wants others to talk to a resident shares the machine with them (User role, or Team machine). Acting on a session that runs there takes a User role too, not only edit access to the session: answering the agent's permission requests and questions, or changing the session's model or options, is refused for anyone else with "You don't have access to <machine>, where this agent runs. Ask its owner for access." (Stop and Compact stay open to every editor). A request that acts for no person (a bot token without an acting user) can't prompt, answer or reconfigure an agent on a machine at all. `Share` opens the machine Share menu: the `Team machine` switch, the owner, residents, people with a `Read` or `User` role picker, access requests (each reads `Requested to use <machine>`) with `Approve` and `Deny`, and a filterable list of teammates to `Add` as users. It has no link, channel or outside sharing. Removing or lowering access a resident depends on first warns that it shuts the agent down. Teammates' machines are not listed here. People never show machines: user cards, hover cards, drawers and chips list none. Agent cards and the agent session pane still show the machine an agent runs or lives on (`Runs on <machine>` / `Lives on <machine>`), with `Request access`, and so do the agent and routine pickers. When an agent's owner loses access to the machine it lives on, the agent stops: its session pane and DM header say `Stopped: no access to <machine>` with `Request access` for the owner, a prompt to it leaves a refusal line in the transcript instead of running, and the owner gets a notification ("<person> removed your access to <machine>" / "<agent> has stopped.") that opens this section. These notifications are filed under the machine and listed in Notifications (Access); clicking the row opens what its newest notification opens. An access-request notification ("requested to use <machine>") opens this section with that machine's row highlighted and its Share menu open; a grant notification highlights the row only. `/settings/runtimes` opens this section; legacy `/settings/harness?pair=…` links remain supported. A Macro computer is listed only under **Macro computers**, not here.
Connection chips in agent replies open this page, including before any account is connected. Cursor's default-model picker uses
the same live model discovery and retains its existing save action. Beside it,
the composer's labeled Effort control (the bottom sheet on touch) offers the
selected default model's own effort stops and saves on change; it is hidden for a
model with fewer than two stops. Changing the default model clears the saved
effort, and a saved effort the model no longer offers shows, and starts
sessions on, the model's default. New Cursor sessions on the default model start
on the saved effort; an effort picked in the composer still overrides it.

The Codex row uses the OpenAI logo and the same icon, button, and status styling
as Cursor. Under **Codex**, choose **Connect with ChatGPT**, copy the displayed device code,
and use **Continue to ChatGPT** to finish sign-in in the provider tab. The Macro
page displays pending, expired, failed, and retryable error states; **Cancel
sign-in** cancels the attempt. After connecting, choose a **Cloud environment**
and click **Save Codex settings** before using Codex. Options show their
repositories. New sessions always use the `main` branch; there is no branch
picker or automatic repository selection. Changed selections display **Unsaved
changes** until the server confirms them. The save button is disabled until an
environment is selected, and when it matches the saved environment.
These choices apply to new sessions. **Disconnect** in the Codex row (accessible
name **Disconnect ChatGPT**) asks for confirmation before removing the connection.
Claude, Cursor, and Connections disconnect actions use the same shared confirmation
dialog (a drawer on mobile); Cancel leaves the connection intact. Claude's row
keeps its layout while status loads, and sign-in details appear only after Connect.
The UI never asks for an
OAuth token.

The Codex section and its auth/config requests were exercised in Chromium with
mocked backend responses on 2026-09-15. Provider login and a full deployed Macro
session were not exercised by that UI check.

### Macro computers

Macro computers are hosted machines a team gets for its agents. They are
included with enterprise licenses and active paid subscriptions. They never
sleep. They sit in `Machines`, behind the
`enable-macro-computers` flag for purchases and Claude account controls, and
need a team: without one the page shows nothing about them. The web asks the
backend (`GET /team/computers/rollout`), which evaluates the PostHog flag and,
in dev only, `COMPUTERS_ROLLOUT_ALLOWLIST`. With the
flag off, the computer UI is hidden (the Macro computers section, Agents and
settings search show nothing about computers; a team owner or admin still sees
an existing computer under Your machines as an ordinary machine they can
rename), while existing computers keep running. Turning the flag off is a
purchase kill switch, not a way to manage computers. Team purchase and offers
return 403 when the rollout is off, missing or unavailable.

**Macro computers** lists every team computer once; its runtime is not listed
again under **Your machines**. Each row uses the same layout as a Your machines
row: status dot, name, one muted line, at most one action, and **⋯** (a sheet
on touch) for the rest. The line is the resources recorded at
purchase (`4 vCPU · 8 GB · 100 GB`; a computer bought when there were
larger sizes keeps its own), then one state: setup progress
(`Setting up · Starting up (2 of 3)`, or **Waiting for space on the
host**), **Starting…** while a power-on runs, **Powered off**, **Not responding**
(past setup but unreachable or restarting after a crash; it comes back by
itself), a fault, or how
Claude is paid for (`Claude: Macro credits`, `Signed in with Claude`,
`Claude: not signed in`; a shimmer while the mode loads). A reservation not
yet converted (`purchasing`) reads like the first setup step,
`Setting up · Creating the computer · 0:12`. The list polls every 3 seconds while any
computer is purchasing, setting up, waiting for capacity, starting or
stopping.

A powered-on computer that has run shows a second muted line: `CPU 12%` and
`Memory 1.8 of 8 GB`, each with a tiny line of the last 24 hours
(`GET /team/computers/usage`, refetched every minute; every team member sees
it). CPU is the share of the computer's CPUs in use; memory is what the
computer uses on its own (shown from a computer's first reading, a minute
before its CPU, which reads `–` until then), and a tooltip says memory shared with its system
image isn't counted. A computer with no reading in the last three minutes
keeps its lines and reads `idle` in place of each value. On phones the two
metrics stack, each with its line at the right edge. A computer that is off, setting up or failed has no such line.

The row's one action is **Retry setup** on a `failed` computer (team owner
and admins; it sets it up again on the same computer), else **Finish setup**
while guided setup is incomplete (only for the team's owner and admins; an
agent teammate's computer counts as set up once its agent first comes online), else
**Sign in with Claude** when the computer is on its own Claude account but
signed out, else none. A failed row's line reads `Setup failed: <reason>`
with the API's `failureReason`, else `Failed`. A row with no action keeps its
**⋯** on the name's line on phones. **⋯** holds,
in order: **Don't ask before acting** (the computer's permission bypass, for
the team's owner and admins, who turn it on only in the app, never from a program or API key; a computer belongs to its team, so it has no Share
menu); **Retry** on a `failed` computer when the row does not already offer
**Retry setup**; **Turn off** (confirm: agents on it stop
until it is turned back on) or **Turn on**; **Switch to Macro credits** or
**Sign in with Claude** (confirm: it affects everyone on the team); and
**Release now** last. A `purchasing` computer has neither power nor release
(the server answers 409 until it is converted). Release asks for the
computer's exact name and says how many agents
it deletes (`<N> agents on this computer will be deleted`, naming them when
there are three or fewer). Team admins and owners get power and release; whoever manages the runtime gets the Claude items.

To buy one as a team admin:

1. Open `/app/settings/runtimes` (mobile: Settings sheet → Machines). The top
   of the page, above every other section, is the **Get a Macro computer**
   panel: "A hosted computer where your team's agents run.", three facts
   (**Always on, never sleeps**, **Runs on your Claude plan or Macro
   credits**, **Included with your plan**), and a large primary **Get a computer** (full
   width on phones). It stays the same once the team has computers; a compact
   one-row variant (`variant="compact"`: "Hosted, always on" with a small
   **Get a computer**) exists for comparison. In **Settings →
   Agents**, a team without a computer also sees **Run coding agents on a Macro
   computer** in the agents list, and **Where it runs** ends with **New Macro
   computer**. For a non-enterprise team with a trialing subscription, the
   panel instead reads "Computers can be added once your trial ends and your
   team is on a paid plan." and on a team with no paid plan (the offer
   answers 422) "Computers need a paid Macro plan. Your team does not have one yet.",
   each with **Go to Billing**, and the Agents entries are hidden. The API
   answers 403 with `code: "team_on_trial"` to the offer and purchase.
   purchase. Showing the panel loads the offer (`GET /team/computers/offer`,
   the one computer Macro sells), so the dialog opens with it already there.
2. **Get a computer** opens the Buy dialog (a sheet on phones), titled **Get a
   Macro computer**: one line with the computer's specs from the offer
   (`4 vCPU · 8 GB · 100 GB`), with no size to pick. A sold-out computer leaves the step showing only "No
   computers are available right now." and "Macro's hosts have no room for a
   new computer. Try again later.", with **Close** and no Name, heads-up or Buy. Otherwise: **Name**, prefilled "<first name>'s Agent Box"
   (**Agent Box** without a first name); "Included with your team plan. It stays
   until you release it."; and under **Buy** the
   heads-up "It's ready in a couple of seconds, on the list with the team's
   other computers." While the offer loads, one shimmering line stands in for
   it and **Buy** is disabled. Every computer request gives up after 15
   seconds; the offer request retries once on a 5xx or a dropped connection
   and never on a 4xx or a timeout. When the offer cannot load the step says
   why, in place of the computer: no paid plan (422) or a trial (403
   `team_on_trial`) with **Go to Billing**; an account outside the rollout (any
   other 403, "Computers aren't available for this account yet.") with only
   **Close**; computers unavailable (503, "Computers aren't available right
   now. Try again later."), the plan check failing (502, "Couldn't check your
   team's plan. Try again in a moment."), a timeout
   ("Loading the computer took too long. Try again.") or a dropped
   connection ("Couldn't reach Macro. Check your connection and try again."),
   each with **Retry**.
3. **Buy** gets it, then
   waits in the dialog, with one status on the button (**Getting your
   computer…**), reading
   `GET /team/computers` every 500 ms until the computer is ready (at most
   five seconds), then, in the same dialog and with no step bar, sets up the
   computer's agent on Macro credits under its default name and ends on its
   Ready (**Chat with <agent>**, below). No toast. Each opening of the dialog
   makes one `purchaseKey`, sent again on every retry, so a retried Buy never
   charges twice. Every refusal means nothing was set up and stays in the
   dialog: no room for the computer (409 `no_room`): "No room for a computer
   right now. Try again later.", the line reading **Sold out** and **Buy**
   disabled until the offer, read again after the refusal, answers (or the name is edited);
   a key used for another purchase (409), a trial (403 `team_on_trial`), no
   paid plan (422), the plan check failing (502), a timeout, or computers
   unavailable (503). Agents are added through
   **Add an agent teammate**, so Buy asks nothing about the agent; its own
   Claude account is brought later from the row's menu (**Sign in with
   Claude**). The row's **Finish setup** reopens the same stepless dialog
   on Ready. The guided variant below (`afterPurchase="guided"` on `ComputerBuyFlow`, not
   used by the app) moves from Buy to **Configure agent** after the same
   wait.

While the computer provisions, one progress line sits under the step bar: the current stage and how long it has taken, "Starting
up · 0:24" (`0:42`, from the API's `setup.stepStartedAt` when it sends one,
else from when the step was first seen here, the first step from the
purchase; "Waiting for space on the host" while it waits for capacity; "Sign
in to Claude", without a timer, once the computer is up). Pressing it
(`aria-expanded`) opens the **Setup progress** list, which stays open across
steps: the same phases the row shows (Creating the computer, Starting up,
Connecting to Macro, Sign in to Claude; the same four on every step, the sign-in marked with a dash as "Sign in to Claude · skipped",
"Not needed", once Macro credits is chosen), done stages with a check and
worded as done (Computer created, Started up, Connected to Macro, Signed in
to Claude), the current one a spinner and its time. A
stopped setup replaces the line with one banner at the top of the dialog:
`failed` says which stage failed and why on one line ("Couldn't create the
computer: the host ran out of disk", the server's `failureReason` in lower
case after the colon; the stage comes from its `failure` kind, and an agent
that didn't start on a connected computer reads "The computer is up, but its
agent didn't start"), with **Retry setup** (`POST .../retry`) and
**Details** ("Retry sets it up again. Contact support if it fails again."); `needs_attention` reads "Needs attention — contact
support" with neither. The agent form below stays usable. Disabled controls
say why beside them (**Buy**: the computer loading; **Complete sign-in**: paste the
code), except **Continue**, whose two fields sit right above it. The row in Machines shows the same live line, `Setting up ·
Starting up (2 of 3) · 0:42`. The dialog closes at any time while setup
carries on; the row's **Finish setup** reopens the same dialog where it left
off. **Let's set up an agent on it** (no subtitle) names the agent Macro
creates on the computer ("<buyer first name>'s Agent", a coding agent that
bypasses permission prompts) and asks **Which Claude should it use?** with a
two-option segmented control, **Your Claude account** or **Macro credits**
(each option's hint is its description and desktop tooltip); nothing is
preselected. Both options must stay reachable at any viewport height: the
step's body scrolls above a footer that never covers it, and the buy-flow
browser test checks both options at 1280x720/600/480 and 390x664/560. The name and
choice apply once the computer is up: the rename (`PATCH /bots/{bot_id}`), then
Claude, then setup-complete.

- **Your Claude account** goes to **Bring your AI**, titled **Sign in to
  Claude**. The sign-in link is minted by harnessd inside the computer, so
  nothing of it can start before the computer connects: until then the step
  explains that, shows a live status line ("Preparing sign-in… Starting up ·
  0:42") instead of a greyed button, lists the sign-in as a later stage that
  unlocks by itself, and offers only **Close** and **Use Macro credits
  instead**. Once connected, the same two-step sign-in as **Sign in with
  Claude** appears (below); after **Open
  claude.ai** the tab title becomes "● Paste your Claude code — Macro". Closed meanwhile, the setup notice
  (below) reopens the modal on that step. The code is pasted in the same modal.
- **Macro credits** skips **Bring your AI**, shown muted with a dash as
  "Bring your AI · skipped" (phones keep "Your AI" with the dash), never struck
  through. Choosing **Use Macro credits instead** after opening **Bring your
  AI** marks it done instead: a check and "Bring your AI · Macro credits".
- A **failed** or stuck setup stops the **Bring your AI** step: it says setup
  stopped before the computer came up and to use the banner's **Retry setup**
  above, with
  no spinner, no elapsed time, no shared-sign-in note and no **Use Macro
  credits instead**.

Macro creates that agent once, on the computer's first connection, with the
handle `@<first-name>-s-agent` (`-2`, `-3`… when taken), on Claude Code's
default model, all channels and the runner's connected apps. Deleting or moving
it never brings it back; if creating it fails, setup still finishes and anyone
can create one under **Agents**. Agents created later on a computer also
default to bypassing permission prompts. Releasing a computer, or its disk
being destroyed, deletes every agent on it.

**Create agent**, the last step, waits in the dialog while setup finishes
(about three seconds: "Setting up <agent>", the button reading **Setting
up…**), then shows "<agent> is ready". Finishing runs rename, the Claude
sign-out (Macro credits only), setup-complete and a status refresh in order,
each with a 20-second deadline and its own span under
`computers.setup.finish` (`setup.finish.step`, `setup.finish.outcome`). A step
that fails or runs out stops there: "Couldn't finish setting up <agent>" with
the reason when it has one (outside the rollout: "Computers aren't available
for this account yet.") and **Retry**, which runs the steps again and reads
**Retrying…** while it does. A caller without manage rights reads "You can't
change this computer. Ask a team owner or admin." with no **Retry**, only
**Close**. Ready has one action:

- **Chat with <agent>** opens the DM with the computer's agent
  (`useOpenAgentDm`, `bot|<botId>`), like an agent's **Message**. With
  `ENABLE_AGENT_DMS` off it is not offered, and **Done** is the action. The
  agent is created server-side when the computer first comes up, so the setup
  steps refetch a cached agents list that lacks it.
- **Add another agent**, a quiet link in the body, opens **Settings → Agents**
  on the **New agent** form with this computer chosen under **Where it runs**
  (`requestCreateAgent(harnessId)` in `agentSettingsState.ts`). Bought from an
  agent's **Where it runs**, the action is **Use for this agent** instead, and
  only closes: the editor selects the new computer when the modal closes.

Closing at any step keeps its place; the row's **Finish setup** reopens it.

**Setup notices.** Buying is asynchronous: the dialog closes at any step and
nothing is cancelled. When the computer first connects, its buyer gets a
`computer_setup` notification (an agent teammate's computer names its agent
instead; see [Agent teammates](#agent-teammates)) ("Your computer is ready: connect your AI and
finish setup", in-app notice, browser and phone push); when first setup fails,
one titled "<computer> could not be set up" with the failure reason. In the
app it shows as a one-minute notice whose **Finish setup** / **Retry setup**
reopens the setup dialog for that computer on **Bring your AI** (a failed
computer shows **Retry setup** in its progress list there), on desktop and in
the phone settings sheet. Clicking the notification or tapping the push does
the same, also on a cold start; the link is
`/settings/runtimes?computerSetup=<computer id>`
(`computers/primitives/setup-request.ts`). The dialog's own "ready" notice,
shown when it was closed while waiting for the sign-in link, is the same
notice, so the two never stack.
The in-app "ready" notice is only for setup left unfinished: it is not shown
while that computer's buy dialog is open (one already up is taken down), nor
once the team's computer list says its setup is complete.

**Sign in with Claude** is a dialog. One screen, two steps: **Open claude.ai** (a button with "Preparing the sign-in
link…" until the computer has made the link, then the link; **Open again**
once used), then the code field with **Complete sign-in**, which is primary
only once a code is typed and says "Checking with Claude. This can take a minute." while it runs.
A failure shows one inline alert with its way out: **Get a new link** (link
expired, code rejected, including the CLI's own "Invalid code", or the
computer's sign-in timed out), **Try again** (couldn't get a link), or send
the code again (malformed code, computer busy or unreachable, or the service
timed out waiting for the computer, which may still have finished). The harness
tells its two 403s apart: `rollout_disabled` reads "Computers aren't
available for this account yet." with **Try again** before a link exists;
after a code was sent the sign-in still waits, so the field stays open to
paste the same code again. A bare 403 (no manage rights) reads "You can't
change this computer. Ask a team owner or admin." with no action, and the
link and code field are disabled. The footer's one action is
**Keep using Macro credits** (closes), or **Switch to Macro credits** (a
confirmation, then sign-out) when the computer is signed in; closing while a
code is checked lets it finish, with a toast either way.
It is titled **Sign in with Claude**, with the computer's own small print
("Everyone using this computer can use this sign-in…"). Success closes the
dialog with "Signed in with Claude", and the row reads
**Signed in with Claude**: the computer holds a one-year Claude credential
(no email or plan to show). Everyone on the team uses it on the computer.

In **Settings → Agents**, agents on a computer read `On a Macro computer ·
<name>`. The editor's **Where it runs** has its own **On a Macro computer**
option with a computer picker; a computer that is off reads `<name> · Powered
off`, its model list comes from the last-known catalog, and a computer never
shows "Could not load models". New agents on a computer default to **Always
bypass**. In the composer's agent picker, an agent on a powered-off computer
stays under **Your agents** with a **Powered off** badge and "Turn its computer
on in Settings → Machines"; it is never "Needs connection" or "Reconnect
machine".

Whoever completed the sign-in, and the team's owner and admins, get a
**Claude sign-in expires soon** notification three days before the sign-in
expires, **… expires today** within its last day, and **… expired** once it
passes; the notification list
row uses the same titles. Each goes out once per sign-in, a later stage
replacing the earlier ones it overtook, and none arrive after switching to
Macro credits. Opening one lands on this section, where **Sign in with Claude**
starts over. People can turn them off under **Settings → Notifications →
Computer Claude sign-ins**.

### GitHub reconnect recovery

When GitHub reports that reauthentication is required, reconnect starts OAuth
without first deleting the current Macro link. Cancelling OAuth preserves it.
Selecting a different GitHub account fails without changing the connection; use
Disconnect first to switch accounts.
A successful callback refreshes the grant; if its old FusionAuth identity was
deleted, all Macro accounts sharing that GitHub account move to the new grant.
Verify reconnect both as the original linker and as another sharing account,
and verify an upstream outage leaves the current links intact and reports an error.
The Macro link survives a failed reconnect, but replacing the FusionAuth grant
is not atomic. A crash or failed restoration may leave it missing; retry OAuth
to recreate it after the provider recovers.

### Devtools

Devtools is for Macro staff. It shows feature flags, logs, and what the app
reports while it runs. Open it in one of three ways:

- **Settings → Debug → Open devtools**. Settings closes and devtools opens.
- The **Toggle devtools** command in the command menu.
- `Ctrl` + `` ` `` on desktop (the Control key on macOS too). Press it again
  to close. Touch devices run no app hotkeys.

On desktop it is a floating window. Drag its header to move it, drag an edge
or a corner to resize it, and minimize it to a pill. Drag the pill to put it
anywhere on screen; click it, or focus it and press `Enter`, to open
devtools again. The window keeps its place and size across reloads, and the
pill keeps its place. Each source the app registers gets a tab; a source with
no tab of its own shows its snapshot as JSON.

A row of quick controls sits under the window's header and beside the pill:
**Record** starts and stops the session recording. On a local stack a flag's
button flips it in the stack's flagPig at once, for the app and the services,
and **Save overrides** shows while flips are unsaved; elsewhere there are no
flag buttons. The sliders button opens **Customize**: tick the controls to
show, move them with the arrows, or **Reset** to the defaults. The choice is
kept in this browser.

On a phone or tablet it is a full-screen sheet with the tabs that work at
phone width: Flags, Logs and Native. Close it with its X button or swipe it
down from the handle.

The Debug page, the row, the command and the hotkey exist only for a user
that devtools allows:

- In production the PostHog flag `enable-devtools` must be on, and the user
  needs the admin panel permission.
- A dev build allows every user. So does a preview build with
  `VITE_ENABLE_DEVTOOLS=true`.
- `VITE_ENABLE_DEVTOOLS=false` turns devtools off for everyone. The Debug page
  then shows only to users with the admin panel permission, without the row.

## Bots

Open **Developer → Bots** to create an account for a program. The page explains
how to add the bot to channels and use its token with the Macro SDK. **Create
bot** keeps Profile and Channels visible. **Advanced** starts collapsed on both
desktop and mobile and contains:

- **Agent → Enable AI agent**: makes the bot available in the model selector
  and lets it respond to mentions, using a chat agent or a connected external
  runtime. Saving an agent configuration enables it regardless of harness.
- **Ownership → Mentionable**: lets teammates find and @mention the bot and
  creates it under team ownership. With the switch off, the creator owns it.
  Only team admins and owners can enable this option.

Open an existing bot to edit its profile, channels, and tokens. Its Agent control
also lives under a collapsed **Advanced** section. Verify that expanding and
collapsing Advanced preserves selected options and does not submit the form.
After creation, copy the **Bot token** before leaving; it is shown only once.

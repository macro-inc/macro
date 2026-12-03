# Notifications

## Notifications view — `/app/notifications`

Behind `enable-unified-notifications`, the bell below Home
on the outer rail (`g i`) opens one list of everything that needs you, newest
first. The flag is on in dev and comes from PostHog elsewhere;
`VITE_ENABLE_UNIFIED_NOTIFICATIONS` overrides it locally. GraphQL Soup has no
dev default, so a local stack shows the view only with
`VITE_ENABLE_GRAPHQL_SOUP=true` (or the flag from PostHog). With the flag off the
route redirects to Home once flags load, and `g i` stays on Home; with it on,
Home keeps `g h`. The retired New Home view's `/app/new-home` and its saved
`new-home` splits open this view.

With unified notifications on, the outer rail and mobile dock show unread dots
from the inbox's `notificationInboxUnreadUpdates` subscription. The updates
follow reads, done, clears and new activity within about a second on each open
tab. Home and the bell light for any unread row and Mail for unread mail rows, as
Notifications lists them. Chat lights only for what its sidebar shows: a channel
row with an unseen top-level message or a mention, thread mentions included. A
thread reply, a reaction or a ping is unread in Notifications and on Home and the
bell without lighting Chat; an invite is listed, and is never unread. Against a
server from before `chatCount` the client drops that field and Chat lights for
every unread channel row. With unified notifications off, the buttons use their
earlier presence checks.
The notification service makes no row for activity it receives while a type
is turned off in Settings → Notifications ("New email", say), whichever the
flag. With unified notifications on, rows made before stay unread, and keep
their button lit, until read or done; with it off, the Mail dot reads the
setting and goes out at once.

Unread numbers are off by default in every environment while their accuracy is
under investigation. Set `VITE_ENABLE_NAVIGATION_UNREAD_COUNTS=true` for a
frontend build to show numbers alongside the unified inbox. The Notifications
button counts all unread rows, Chat counts the channel rows that light it, and
Mail counts mail rows. Counts above 99 show as `99+`. Home keeps a dot on the desktop rail.
On the mobile dock the Home bell opens Notifications and carries the total.

Each list row is one row of the server's notification inbox
(`user.notificationInbox`): an email thread, a channel's top-level messages, one
top-level message with everything about it (its replies, mentions and reactions,
once there is more than one thing), an entity's comments, a task assignment, a
pull request, a calendar event, an access request or grant, or an agent session.
A top-level message that mentions you has its own row, with its thread; an
entity's comments stay on one row even when one mentions you. The server decides
all of this (`crates/notification_inbox/src/domain/rows.rs`), so live updates and
reads stack the same way. A row shows who it is from (an avatar, an initial for a
sender known only by name such as an email's, or the kind of notification for a
reminder), with a badge on the avatar's corner saying what kind it is, in the theme's color for
the entity it is on, as on that entity's icon elsewhere (Channel,
Message, Mention, Reply, Reaction, Email, Comment, Invite, Access, Agent, Task, Pull
request, Event or Reminder; a stack's newest notification decides, except that a
mention stays one). It is as tall as it has something to say: who did it (for example
**&lt;first name&gt; assigned you a task**); what it is about;
and up to two lines of what was said. An email has all three (sender, subject,
snippet), a message in a channel has no middle line, and a task has no last one.
Rows sit flat on the panel, each with a hairline below it that starts where its
text does (none above a date divider). An unread row has a dot in the gutter
left of its avatar, centered on it, as in Messages; a read row leaves the gutter
empty, so avatars stay in line. An unfolded notification of an unread stack has
its dot just left of its own smaller avatar. Several notifications on a row make a
stack: it names who, what they share (the top-level message when a notification carries it, the
channel, session, document or thread), and the newest line, with its sender when
there are several people.
Choosing a stack opens it and leaves it folded; only its caret unfolds it. At phone
width the caret sits on the first line; wider, it sits at the bottom of the row with
how many more (**2 more**) and, once open, reads **Hide** in the same place and
again at the bottom of the stack; either folds it. The row stays exactly as it
was, its notifications list below it indented to its text, and the other rows
stay as they are. Each unfolded notification opens that notification:
its message or reply, its comment, or an agent's turn. A channel invite and an
email have no message of their own, so they open the channel or the thread.
A stack stays open as new notifications land. The first line ends with the time. With a pointer, hovering a row hides its time and shows Mark done in its place, as on an unfolded notification, so nothing moves. Touch has no Mark done button. The author is
the row's actor: a Macro user by first name, an agent by its bot name, or
**Macro**; a row from outside Macro names its email sender, and GitHub rows
keep the GitHub login. A row type, author kind, or button this build doesn't
know yet shows as a plain row with no author and no button.
Date dividers split the list into Home's sections (**Last hour**, **This
morning**, **Yesterday**, and so on), by each row's newest notification; `j`/`k`
skip them.

Click a row or press Enter to preview it beside the list, opened at the
notification's message, thread, or comment. Links and mentions in a row's
text are part of the row: clicking or tapping one opens the row, never the
link, and Tab skips them. A conversation's composer takes
focus, and Esc returns to the row; see
[composer focus and Esc](channels.md#composer-focus-and-esc). The shown row and stacked
notification live in the URL (`sN.inbox.row`, `sN.inbox.item`), so each opened
row is a history entry and browser or split back returns to the previous one;
stepping with `j`/`k` and moving on from a done row replace the entry instead.
On desktop, a new split shows the list beside its empty preview, like any
split wider than 720px. In splits 720px wide or narrower the list fills the split until a
row opens, which then fills it with **Back** (left arrow) returning to the list,
as does pressing the bell on the app rail again; a calendar event shows Back in
the Calendar's header. Wide, with the list hidden, the preview's top bar offers
**Show navigation**.
Previewing marks the row seen, including
notifications the row hides, and drops its unread dot. With a preview open, `j`/`k` move it along the
list and through unfolded notifications; `l` or the right arrow unfolds the focused
stack and the left arrow folds it from anywhere inside it. Opening a notification
marks its whole row seen. Each unfolded notification has its own **Mark done** on hover, or `e` while it is focused, or a left swipe on touch: it completes that notification and the ones about the same message, the stack counts one less, and the stack's last one completes the row; a preview of it, and the list's focus, move to the stack's next notification (to the row when one is left). Undo works as for a row. Choosing what's
shown again with a click or Enter re-aims it; Home on the first row or End on the last
leaves an item's preview as it is, so a key pressed in it next, such as `n` from a
thread's Reply, stays in it (a calendar event is re-aimed either way, as on Home). A calendar event or join request opens the Calendar
beside the list at the event, at `/app/notifications/calendar/<period>` with the
event in `sN.calendar.*`, with the row in the same entry; the list keeps its place.
A project shows beside the list as well, at the discussion message its
notification names, as Home previews one; when another split already shows the
project, a click or Enter brings that split forward and focuses it instead, as for
any open item. A preview that reaches an item open in another split by `j`/`k`
or the arrows, by moving on from a done, or by Back and Forward leaves the list
active, so `e` and the arrows keep working there; it says **Content already
open**, or for a channel message moves that split's channel to the message.
Shift-click or the
alternate key opens a new split, a project's at that message, or moves a split
already showing the project there. Hover a row and choose **Mark done**, or press `e`, to complete that row
only: the channel thread stays when the channel's top-level row is done, and an
open preview and the list's focus move to the next row, so `e` again completes
that one and the arrows go on from it. A toast offers **Undo**, as does
`⌘Z`/`Ctrl+Z`. A new notification in a done row brings it back. An empty inbox
reads **You’re all caught up**; with nothing chosen the pane reads **No
notification selected**.

Rows carry the buttons the server lists for them under their text. An access request offers **Approve** (grants the level asked
for) and **Deny**; a request to join an event you shared offers **Accept** and
**Decline**. Deciding disables the buttons until it finishes, shows a toast
(**Access granted**, **Access request denied**, **Added to the event**,
**Join request declined**), and removes the row; a failed decision leaves the
row and says so. An agent waiting for you offers **Answer** and a granted
access request **Open**; both open the row as choosing it does. A pull request
whose review was requested offers **Review**, which opens the pull request on
GitHub and marks the row seen.

**All** and **Unread** under the header switch the list (`1` and `2`, or Tab, also
switch), and the choice is kept per user across reloads. Unread reads only unread
rows from the server, so it pages through unread rows alone; a row read elsewhere
leaves it and new activity brings one back. A row you read under Unread, or a
stack you're going through, stays until you next switch or reload.
With nothing unread, Unread shows **You're all caught up**.

**Clear notifications** (double check, beside the filter; a sheet beside the
filter pill on touch) offers **Clear today** (everything since local midnight,
the rows under the list's today sections), **Clear all**, and **Clear by kind**
for each kind the filters show. It acts on the whole inbox, not only the
loaded rows, and never on a kind the filters hide; under Unread the choices
read **Clear today's unread** and **Clear all unread** and take unread rows
only. While a type filter is on, the menu (and the sheet) first says what a
clear takes, under the filter's funnel: **Filtered to Mentions and Email**,
naming up to three kinds and counting the rest (**Mentions, Replies, and 5
more**). Its choices then read **Clear today's filtered** and **Clear all
filtered** (**Clear today's filtered unread** and **Clear all filtered unread**
under Unread), and they still reach across the whole inbox for those kinds, not
only the loaded rows. Under Unread, Clear by kind reads **Clear unread by
kind**. Clear by kind lists the filtered kinds, and is left out
when one kind is filtered, since Clear all filtered takes it. Clearing marks the
rows done, but unlike a row's Mark done it doesn't archive email threads; a
cleared email row stays gone until new mail arrives. The clear belongs to the server: it finishes even if the tab closes, the
connection drops or the server restarts, and it takes only what had arrived
when it started. Its rows leave at once, on the reader's other devices too,
and none comes back while the clear works or as it ends, including rows from
pages the list reads meanwhile. A
toast says how many were cleared and offers **Undo**, as does `⌘Z`/`Ctrl+Z`; a
large clear that is still at work says **so far; still clearing**, then
announces its final count. Undo works while the clear is still at work and
stops it. Undo, of a clear or of any Mark done, brings each notification back
as it was: unread ones stay unread, and anything the reader changed since the
clear is left alone.

**Filter notifications** (funnel, or `f`) offers **Type** checkboxes that start
checked: Mentions, Replies, Messages, Comments, Email, Tasks, Pull requests,
Calendar, Access requests, and Agents. Uncheck a kind to exclude it. **Only**
isolates a kind; the isolated kind offers **All** to restore everything. These
shortcuts appear on row hover or keyboard focus on desktop and stay visible
on touch. Space toggles a desktop row, Shift+Enter activates its Only/All
shortcut, and Enter selects it and closes the menu. **Select all** and **None**
sit above the choices. None shows no results, disables Clear notifications,
and stays empty after reload. Select all includes future server kinds too.

Mentions covers channel and comment mentions; Replies covers channel and comment
threads. A row listed under multiple kinds appears once if any selected kind
matches. Clearing any matching kind takes that row whole. The trigger counts
excluded kinds. **Reset filters** restores all kinds without changing All/Unread.
Choices persist per user; legacy empty selections migrate to all, preserving
what was visible. The touch sheet keeps Reset and **Show notifications** in its
footer; Show notifications dismisses the sheet, since changes apply immediately.
Selections without matching rows show **No notifications match these filters**.

**Display options** (sliders, beside the filter and Clear, desktop only) offers
**Condensed** and **Notification settings…**. Condensed (kept per user) shows
each row as Home's row for the same entity: icon and name; the reply icon and
"who in #channel" for any row about a thread (replies, mentions, reactions);
"who commented on" for a comment. On hover the time shows and Mark done takes
the unread dot's place. Condensed rows sit under Home's date dividers, and a
condensed stack stays one row. **Notification settings…** opens **Settings →
Notifications**, which decides what is delivered at all (including push and
email). Touch has no Display options and always shows full rows.

### Feed of cards (prototype)

Behind `enable-notifications-feed` (on in dev, PostHog elsewhere,
`VITE_ENABLE_NOTIFICATIONS_FEED` locally), desktop **Display options** start
with **Layout**: **List** (the default, the list beside its preview) or
**Feed**, kept per user like Condensed. With Feed, desktop Notifications is one
centered, scrolling feed of cards, with no list beside it and no preview pane,
so rows are read and answered without opening them. Its header has the view's
title, **All** / **Unread**, and on the right **Filter notifications**, **Clear
notifications** and **Display options**, which keeps Layout and Notification
settings but not Condensed, since the feed has no rows to shorten. The feed is
the same at every desktop width, a narrow split included; touch devices keep
the list and offer no layout. While the inbox loads, fails to load, matches no
filter or is empty, the list's own states show in the feed's column.

The feed has one row per inbox row, a stack being one row (stacks don't
unfold here), in the list's order and under its All/Unread and Type filters. A
row is a card and, outside the card on its right, a rail of three round
buttons:

- **Mark done** (the green check) marks the row done, as the row's Mark done
  does.
- **Open** opens the row in place of the inbox (Shift-click: in a new split)
  and marks it seen.
- **More actions** opens a menu: **Copy Link**, **Open in new split**, **Mute
  notifications** where the app can mute what the row is about (the shared mute
  menu as a submenu: forever, the timed presets, a custom time, Only @mentions
  for a channel; **Unmute notifications** once muted), and **Mark Unread** on
  an email that is read.

In a pane narrower than about 1350px the rail sits inside the feed's column
and the card is that much narrower.

A card has the row's avatar and first line, what it is about, its kind (with
**N notifications** for a stack) and an unread dot. It has no X and no row of
buttons; a row's own answers (**Approve** / **Deny**, **Accept** / **Decline**,
**Answer**, **Review**) are the card's footer, which only such rows have. What
is in the card depends on the kind of row, and each is the app's real
component, never another view opened inside the card:

- A row of channel messages (a direct message, a channel's messages, a thread,
  a mention) shows each message it is about as the channel shows it, oldest
  first: its sender and time, its reactions, its thread's replies, and on hover
  the channel's own action menu (react, reply in thread, copy link, copy
  text). A notification inside a thread shows the thread from its first
  message, once, with all of its replies open, so the reply the row is about
  is there. Until a message and its replies have loaded, a message-sized
  placeholder holds its place, so the card draws once rather than growing; if
  the message can't be shown (deleted, or its read failed), the card shows
  what its notifications say as text. The messages scroll inside the card once
  they are taller than about 48rem, resting at the newest. **Reply** on a
  message opens the thread's own reply input under it. Below the messages is
  the channel's own input, **Reply to &lt;person or #channel&gt;**, for a new
  message to the channel; it is the same composer over the same draft as the
  channel's, so text left on a card is in the channel's composer when it
  opens. A message sent from it joins the card's messages until the view
  closes. **N earlier notifications** says when the row stands for more than
  it loaded.
- An email shows its thread as Mail's thread view does, without the subject,
  tags and participants above it: earlier messages collapsed (with **Show N
  hidden messages**), the latest open with **Reply**, **Reply all** and
  **Forward**, and the reply composer once Reply is pressed or when the thread
  has a draft, which is the thread's own draft. The thread is as tall as its
  messages up to about 48rem, then scrolls inside the card. Until the row is
  shown or the reader works in the card, the mail shows without its remote
  images (and without Macro's read-receipt pixel), so no sender is told it was
  opened; they load once it is, and stay while the card is on screen.
- A comment on a Markdown document shows its comment thread, the one the
  document's margin shows, with its reply input open (**Send a reply**), once
  per thread the row is about. A row with a comment from before comments were
  messages lists what its comments say as text instead.
- A pull request lists its notifications, then the PR's status, author, link,
  size and labels. **Expand** grows the card to the whole PR, its description
  and timeline, and **Collapse** shrinks it back.
- An agent session shows its transcript, resting at the newest message and
  scrolling inside the card, with the session's own composer under it. Until
  the row is shown or the reader works in the card, it updates when the row
  gets a new notification; from then on it follows the session live.
- A Markdown document or task lists its notifications, then the document
  itself: a task's status, assignees and dates, and its body, read-only and
  cut at about 20rem with **Show more**. Showing the row puts the document's
  editor in its place, at the same height, as the preview pane would.
- Any other row (a project, an access or join request, a calendar event)
  lists its notifications oldest first, each with its sender, time and full
  text (links and mentions inert, as in the list). Showing it opens nothing
  inside the card; **Open** shows it, and a calendar event's **Open** shows it
  in the Calendar.

The list's keys work without the list: `j`/`k` and the arrows move from card
to card, marking the card they are on with a quiet outline and scrolling it
into view, and `e` marks that card's row done. Enter shows the card's row:
its outline turns to the accent, and a conversation's channel input takes the
keyboard. Pressing a card shows its row too, and so does working inside it
(typing, pressing Reply, reacting, expanding a PR); the keys go on from it:
press a card, then `e`, and that row is done. Esc in any input of a card
returns the keyboard to the feed. Once a row is shown, moving with the keys
shows the card they reach.

Reads follow the list: showing a row marks it seen, exactly as previewing it
does, and so do the rail's Mark done and Open. A card being on screen, or the
keys passing over it, marks nothing, whatever the card shows: a visible
channel message, email thread, comment, PR, session or document is unread
until its row is shown. Nor does a card show the reader as present: it doesn't
add them to the live viewers of its channel, document or session, nor count
the session among the ones they viewed, and its messages update when the row
gets a new notification, not live. Showing an email's row marks its thread
read as opening it does (following **Mark as read when opened**). A shown
document's editor reads and tracks it as the pane's preview does, and claims
it: a document open in another split is activated there instead. No other card
claims anything, so the same channel, thread or PR can be open in another
split.

Only cards in or near view are mounted, so only their content is fetched; the
shown row's card, the one the keys are on and the one holding the keyboard
stay mounted while scrolled away. Scrolling the feed near its end loads the
next page, as does a page that ends above the fold.

Verify at 1440px with the flag on: choose **Display options → Feed** and back
to **List**, and reload to see the choice kept; with Feed, no list shows beside
the feed, and the rows match the list under All, Unread and a Type filter;
each row has its rail outside its card, and More copies its link and mutes it;
move with `j`/`k` and see the marked card stay in view; scroll through unread
rows and see them stay unread, in the feed and in Chat, Mail and the document;
open a never-opened thread's card and see it draw once, without growing;
hover a message in a channel's card and react, then reply in its thread; type
in a card's channel input, open the channel, and find the draft there; send a
message and see it join the card and the channel; press Reply all in an
email's card, see the row turn read, and find the draft in Mail; answer a
comment from its card; expand and collapse a PR's card; write in an agent
session's card; press a task's card and see its editor take the picture's
place without the card moving; mark a row done from its rail and Undo it;
narrow the split below 720px and keep the same feed.

On touch devices the dock's bell (**Notifications**) opens this view with the
flag on, as the list alone under the floating controls Home, Email, Tasks and Drive
use: the filter drawer (Type), then All and Unread pills. Rows keep the same anatomy with 44px targets
and inline row buttons; at phone width they have a larger avatar and slightly larger
text; a read row there fades its avatar and mutes its text, so unread rows stand
out. A tablet keeps the desktop's sizes. Tapping a row or an unfolded notification opens it
full-screen in place (a company's or contact's Discussion row at its message, as the
desktop preview does), tapping a stack's caret unfolds it, a left swipe marks it
done (with the same Undo), and pulling down refreshes. A done on touch (a swipe, or a
row button that completes the row) folds the row's height away before the row leaves,
so the rows below slide up; with reduced motion it leaves at once. Hover controls and the preview pane are desktop-only. The
dock keeps the bell active while the view shows.

The list updates live, without a reload, and a live change never remounts a row:
list items are one object per row id and each row reads its row's latest data
(`primitives/inbox-date-headers.ts`). Scrolled down, a row landing above what
you're reading doesn't move it.

Verify with two accounts and the inbox left open: two top-level messages in a
channel stack on it; two reactions to your message, or a reaction and a reply, stack
on that message and leave the channel's row; comments in different threads of a
document share one row. Each appears within a second with no reload. Unfold a stack
with its caret and choose each notification: the preview moves to that message or
comment, and stays there as new ones land. Marking one
done leaves the others, Undo restores it in place, and a new notification in a done
row brings it back with only what's new.

## Reading items

Opening or previewing an item clears the unread dot immediately, before its
read request completes. Home, Mail, Drive and Tasks share this behavior for
Markdown/tasks, legacy AI chats, email, calendar events, agent sessions, CRM
records and pull requests. Loaded call/project notifications use the same policy.
Email clears both the mailbox unread state and reminder notifications, using the
thread's owning inbox; with **Mark as read when opened** off (Settings → Email →
Behavior) it clears only the notifications, and the thread and its row stay
unread. A failed notification write restores its dot; failed REST
mailbox writes refresh the affected thread. Direct document/chat/PR/email links
mark read when their content mounts, without an extra timer.

Check click/tap, Enter, keyboard preview following, next-item navigation and
mark-done advance. With writes held pending, the dot should already be gone;
fail the write and verify that the dot returns and reopening retries. Include
email from a secondary inbox and a received thread with a draft reply. Mark an
open email unread explicitly and leave it open: the mount marker must not keep
marking it read. Local-only drafts must not issue a mailbox read.

Channel/thread rows retain their scoped reads, and message readers still require
actual visibility; opening another entity must not mark hidden replies seen.

Modern project **Mark read** and **Mark done** actions
target all of the project's notifications, including notifications absent from
the loaded feed. The target is `INITIATIVE`; legacy Drive folders retain the
separate `PROJECT` target.
Check both actions with a partially loaded notification feed. This mapping does
not add read-on-open behavior to project routes or folder navigation.

## Notifications

Browser notifications must arrive while Macro is in a background tab, not just
when it is visible. With browser permission and in-app delivery enabled, switch
to an unrelated tab and trigger a notification from another session. Check that
the alert arrives before returning to Macro and does not repeat on return. Try
with one Macro tab and with several all hidden; only the elected notification
leader should show the alert. This does not promise delivery after every Macro
tab is closed or the browser suspends the page.

GraphQL notification callbacks run on network receipt, independently of the local
cache, which parks while all Macro tabs are hidden. Cache updates and channel
reconciliation catch up afterward. The backend-free `parking.browser.e2e.ts`
regression exercises that boundary with real storage and simulated visibility;
OS banner presentation still needs the manual check above.

For delayed cache catch-up, find `notification.receive` by `notification.id`.
Its linked `graphql.subscription.cache_queue` and
`graphql.subscription.cache_apply` phases distinguish waiting behind an earlier
event from applying the event to storage. Receipt completes without waiting for
these phases; listener errors mark receipt, while cache errors mark application.

In the desktop app, **Settings → Notifications → Delivery → Desktop notifications**
controls system notification delivery for this installation. The Notifications
page is always present, in the same place on web, desktop, and mobile; Account
has no notification switch.
Turning it off takes effect immediately and persists across app restarts; turning
it on requests permission and resumes delivery when authorized. On macOS the
switch reads the actual system authorization, and enabling it requests macOS
permission if it has not been decided. If macOS reports denial, enabling the switch
shows directions to **System Settings → Notifications → Macro → Allow notifications**
without requesting permission again; returning to Macro refreshes the switch.
It does not change inbox items or other devices. Focus and presentation settings
can still suppress alerts even when authorization is granted.
Verify off/on and persistence after restarting; on the Notifications page, a failed
toggle should show an error toast and allow retry.

On macOS builds with notification activation, clicking an alert restores and
focuses Macro and opens that notification's message, thread, or document location.
The native notification retains its destination across app restarts, and startup
waits for the layout before opening it. Receipt and dismissal must not navigate.
Verify two alerts with different targets by clicking the older one, then repeat
with Macro minimized, hidden, and quit. Test a channel reply and a document
comment to check the location inside the entity, not just the entity itself.
This requires a full native macOS release; frontend-only updates cannot add the
response delegate or repair destinations in previously delivered alerts.

In a signed macOS release, an alert from a person shows their avatar in place of
the app icon, their name as the title, and the channel or document name beneath
for group conversations; direct messages show only the sender. Alerts from one
conversation stack together in Notification Center and play the default sound,
unless Macro plays its own notification sound for that alert (see below).
Verify a channel message, a direct message, a document comment, and a reminder
(no sender: app icon and the combined title). Local and ad-hoc builds lack the
communication entitlement and show the app icon with the sender and subtitle.

On Linux desktop builds with native notification activation, clicking a system
notification (or its **Open** action) restores/presents Macro and opens that
notification's target using the normal in-app navigation. Dismissing or expiring
an alert must not navigate. With two alerts, click the older one to check that the
correct target opens. Also test with Macro hidden/minimized and on another
workspace: Wayland focus requires the notification daemon to supply an activation
token. This needs a native AppImage update, not just a frontend update; an older
binary reports **Update Macro to receive desktop notifications.** Activation is
supported while the app process is running, not after quitting it. The isolated
Linux WebKit/D-Bus regression is `bun run native:e2e:notifications`; compositor
focus behavior still needs a real Wayland/X11 desktop check.

On Windows builds with notification activation, clicking a toast, from the
banner or from Action Center, brings Macro forward and opens that notification's
target, also after Macro has quit. Dismissal must not navigate. Verify two
toasts with different targets by clicking the older one, then repeat with Macro
minimized, behind another window, and quit. Check the window comes to the front
rather than only flashing in the taskbar. An older native build shows toasts
that open nothing.

On iOS builds with durable push navigation, a tapped channel push chooses the
first route after verifying its recipient account. Cold launches open the
channel in front of Home, retaining the header Back chevron and swipe-back
destination. Verify both return to Home without reopening the channel first.
A failed or stalled native bridge must release startup within 1.5 seconds;
the app can show its auth or retry UI while retaining the tap. If the bridge
recovers later, the tap uses
normal navigation without resetting the current page to the app root. Check
both listener attachment and pending-intent reads, including a tap delivered
before the pending read stalls. Receiving a push without tapping it must not
navigate.

On iOS, Macro stays visible whenever it leaves the foreground without a tap:
opening the app switcher, Control Center, or Notification Center over it keeps
its content on screen, including on its switcher card. A tap on a banner over
the open app navigates in place. A tap that opens the app from the background
or the Lock Screen goes from the system's blank launch screen to the
destination, never through the previous page. A tap in Notification Center
pulled down over Macro reveals the same blank cover, then the destination.

For an iOS warm resume, leave the app running past its startup timeout before
backgrounding it. Tap an uncached notification without a direct channel target
and fail its notification lookup: the app must reveal the existing page and
show **Failed to open notification.** A later tap must still open normally.
Also stall navigation or its native acknowledgment: after eight seconds the
frontend releases the cover without discarding the pending destination. Duplicate
delivery must not restart that deadline; a newer tap must get its own deadline.
`notification.cover_timeout` is recorded on the notification-open trace. This
frontend recovery requires responsive JavaScript and native IPC; verify actual
iOS presentation separately from browser bridge simulations.

On iOS, Macro requests provisional authorization at launch, so
**Settings → Apps → Macro → Notifications** exists before any prompt, and a
signed-in device registers for pushes that arrive quietly in Notification
Center. A quiet push counts as delivered, so those users get no email digest
for it. The in-app **Mobile notifications** switch and enable prompt stay off
while delivery is provisional; turning either on shows the system prompt.
A quiet notification's **Keep → Deliver Immediately** authorizes Macro but
leaves banners and the Lock Screen off: the switch shows on, iOS never prompts
again, and only iOS Settings turns banners on.
Verify on a fresh install: the Settings row appears without a prompt, the in-app
prompt still appears, and upgrading from Settings or from a quiet notification's
**Keep → Deliver Immediately** turns the switch on when Macro returns from the
background. Notification Center pulled down over Macro does not background it,
so the switch updates only after the next return.

On native Android, enable notifications in Settings while signed in. Android 13+
also asks for system permission; the system's **Activity** notification channel
must be enabled. Remote push owns system notification display after registration,
so the same WebSocket event should not create a second local notification. Tapping
a notification opens its target; simply receiving one does not navigate. Check
this with the app foregrounded, backgrounded, and after ordinary process death.
Logout clears delivered notifications and disables receipt for the old account.
In the desktop app, which shows notifications from the Soup websocket rather
than push, sign out and sign in as another account (also without signing out
first): no notification for the first account may appear. The second
account's socket has a `graphql.websocket.identity_check` span recording
`websocket.identity.outcome: verified`; a check for the first account's socket
can end otherwise (`mismatch`, `superseded`, `closed`).
After a transient native listener failure, verify that notification taps recover
without restarting the app. Android alerts without display text show
`New notification`; silent read/done clears must remain silent.
Also verify logout and notification opt-out while registration is pending: late
backend or native completions must leave the receiver disabled. If a new account
signs in before cleanup finishes, its registration must remain active afterward.

Mute indicators must use the current account's query data, not a retained copy
from the previous session. Verify a same-tab sign-out/sign-in with the second
account's muted-items request delayed: show no previous-account mute indicators
while that query is pending, then apply only the second account's response.

Toast regions are labeled `Notifications (alt+T)`; seven empty live regions always exist in
the a11y tree (ignore them when parsing snapshots).

Toasts with supporting details show their actions below the description. Without
supporting details, a single action sits beside the short title. Undo and navigation
actions use icons only when useful: Undo and recovery icons lead, Open has a
trailing open icon, and Open split has a trailing split icon. View, Dismiss,
Not now, and Maybe later remain text-only. Desktop Undo and navigation toasts
replace **Dismiss** with a close icon on the right. On phones, swipe left or right
to dismiss. Closing the toast does not perform Undo or change its expiry. Optional
setup prompts use **Not now** instead of **Dismiss**. Recovery and update-ready
prompts use **Maybe later**, except draft-save recovery uses a desktop close icon
and keeps **Save as new draft** as its only action. Dismissal keeps the same
suppression behavior.
Recovery prompts have danger-colored titles and subject icons: mail for inbox-only
reconnect and email access, a calendar for **Reconnect email and calendar**, and
a plug for integration reconnect. Draft-save recovery uses the default error
icon and danger color. Their descriptions and Save, Reconnect, and Try again
buttons remain neutral, not destructive. The update-ready prompt is distinct:
it uses the Macro logo, the standard neutral toast background and border, an
accent **Reload** button, and secondary **Maybe later**. Its title remains
**A new version of Macro is ready** in neutral ink.
Leading icons align with the title's first line even when the title or actions wrap.

Staff Noise emails still create in-app notification rows, but do not send a new-notification
event over GraphQL or the legacy WebSocket gateway, so they do not trigger browser popups.
Those rows are available on the next fetch/refetch. Signal delivery and the existing
staff/customer eligibility rules are unchanged; no browser eligibility request is needed.

Discussion composers on projects, companies, contacts, documents, tasks, and PRs
use the shared channel/AI composer surface, 26.25px desktop corners, 15px desktop
text, and a circular neutral Send button. Edit with AI uses the same composer treatment.
Inline comments, replies, and their edits use a plain
input without a surface background, rounded frame, or shadow. Attachment and
formatting actions stay available.
On phones, projects, tasks, and companies use the shared Discussion entry and
sheet with a pinned new-comment composer. The thread shrinks around the keyboard
without moving the sheet. Ordinary documents and tablet tasks keep their
new-comment composer in the accessory dock above navigation, using the channel
input's compact pill and expanded surface. New is hidden when that docked
composer is available; list screens keep New. Users without comment permission
have no comment composer.
The floating Ask AI input appears only on the AI/Agents view.

On touch devices, an email thread's floating action bar has Previous email and
Next email arrows beside the larger Mark done checkmark. The arrows follow the
source list's filtered order, skip non-email items, and disable at its ends.
They keep working from the thread's former neighbours after it leaves the list.
`J` / `ArrowRight` and `K` / `ArrowLeft` use that same order in the Email view.
Arrow keys in a reply editor or other text input keep their normal editing behavior. They do not wrap; a thread
opened without a source list has disabled arrows.
Mark done archives the current thread and opens the next email in that same
filtered list, loading pages until another email is found or the list ends.
On native mobile, stepping replaces the current email while preserving the
filtered list behind it for swipe-back. In the newer Email view it retargets the
view-owned detail stack instead of opening another block. To verify, open the
first email from Signal or Noise, tap Next and then Previous, and return to the
same filtered list.
Leaving the email cancels pending
navigation and archiving while a page loads. At the end it opens the previous
email; with no neighboring email it stays on the archived thread. Mark as not done
does not advance. Undo restores the archived email and returns to it.

The mobile reply/forward drawer uses matching circular glass buttons for
discard, attachments, and send, with the dock's button/icon sizing and regular
Phosphor icons. Send remains disabled until the draft is valid and shows a
spinner while sending.

The mobile new-email composer nests the channel-style Send button inside its
top-right glass toolbar, with an even 5px inset on the top, bottom, and right.
The toolbar is 46px tall; attachment and schedule controls align with Send.

Channel, email, Markdown, and composer body text use `text-base`: 15px at the
default root size. Supporting `text-sm` text is 14px and `text-xs` is 12px.
Desktop and mobile share this scale, with accessibility text scaling preserved.

Desktop channel and AI composers use an `Attach files` paperclip that opens the file picker directly, without a plus menu. Comment composers open the image picker directly. Channels and DMs always open in message mode; create tasks through the task creation dialog. Shift+Enter, including an empty new line, expands channel and AI inputs so text starts above the toolbar at the left inset. Sent AI message bubbles use the ink fill with a contrasting foreground in each theme.

### Macro computer agent sign-ins

`agent_sign_in_expiry` notifications (inbox, browser, and phone push) carry the
agent (`claude` for now) and warn the person who signed a team computer in to
it, plus the team's owner and
admins, that the sign-in expires soon (three days out), expires today (its last
day), or expired (passed). They name the computer and
open **Settings → Runtimes**, where the computer's **Sign in with Claude** runs
the paste-the-code flow; see the
[Macro computers walkthrough](settings.md#macro-computers). To check one
without waiting days, set the computer's active `harness_account_logins` row's
`expires_at` to within three days on a local stack: the notice arrives within a
minute.

`computer_setup` notifications (in-app notice, browser, and phone push) tell a
computer's buyer that first-time setup finished ("Your computer is ready:
connect your AI and finish setup") or failed ("<computer> could not be set
up", with the failure reason the computer's status shows). They carry the
computer id, name, and outcome; opening one reopens that computer's setup
dialog on Bring your AI (see the Macro computers walkthrough in
[settings.md](settings.md)). An agent teammate's computer notifies its
inviter with the agent instead (`agent { userId, name }`): "<name> is ready",
with **Message <name>**, or
"<name> couldn't be set up" with **Retry**; opening it goes to the DM or to
Team → Members (see Agent teammates in [settings.md](settings.md)). With
`enable-agent-teammates` off (or not loaded yet) the agent's setup toast is not
shown, and opening its inbox row reopens the computer in Settings → Computers
like any other computer.

### Agent sessions

An agent's finished turns and questions (`agent_session_settled`,
`agent_session_waiting_for_input`) go to the session's owner and the people
who prompted it, each on the session's agent row. A session started from a
thread is hidden, and its rows show only for people who follow it: anyone who
types a prompt into the session itself, and, from the moment it opens, the
owner of a session a task assignment opened (an agent added to a task's
Assignees, by a person or by an agent acting for them, or a task taking a
Project's agents when it joins the Project; the owner is the person behind
that change). A session started by mentioning an agent in a thread stays
hidden until someone prompts it directly; its replies land in the thread.
Verify by assigning an agent to a task: without prompting the session, it is
in your Agents list, its turn end reaches your inbox under your notification
settings, and the agent can ping you about it.

## Pings

Agent code (ExecuteCode) and SDK scripts ping people: they put a notification
they write on an entity with `macro.notifications.send({ body, link, to? })`, which
calls `POST /user_notifications/send` on the notification service. It becomes a
ping (notification kind `ping`): in-app, desktop/browser alert and phone push, all
subject to each recipient's preferences (**Settings → Notifications → AI →
Agent pings** turns them off; a muted or snoozed entity stays quiet).

Sending is behind the `enable-agent-notifications` flag, read for the sender:
with it off the call answers 403 "agent notifications are not enabled for this
account", and 503 when the flag cannot be read. The same flag shows the Agent
pings setting, and its entry in settings search, in the web app. On a local
stack both sides are on for everyone; `VITE_ENABLE_AGENT_NOTIFICATIONS=false`
turns the web side off there. A deployment asks PostHog, and the notification
service needs `POSTHOG_API_KEY` to do so: without it nobody can send.

`body` is the whole message: required, at most 280 characters once trimmed
(400 "body is longer than 280 characters" past that, 400 when blank). A ping
has no title; who sent it and what it is about frame it.

`link` is what the notification is about: a document or task, a channel or
one of its messages, an email thread, a folder, a project, a calendar event, a
company or contact, a chat or a listed agent session. `to` is one user or a
list, and defaults to the sender. The sender must be able to open `link` (404
otherwise). Each recipient who cannot is skipped and returned in `skipped`
with reason `no_access`; nobody is given access, and the call still succeeds
for the others. Recipients are also skipped as `not_listed` or
`recipient_limit` (below). It returns `{ notified, skipped }`. Recipients who have the
kind turned off are in `notified`: the sender is not told their settings. A
background run that may send nothing (`no_send` scope) cannot ping anyone,
itself included: the request is refused before it reaches the handler.

Two guards stop a looping program from flooding people. The same body about
the same `link` to the same recipients from the same sender is
delivered once in each ten-minute window. Windows are fixed spans of the
clock, so a repeat that falls in the next one is delivered again; a dropped
repeat still answers 200. One call
names at most 100 recipients (400 past that), and a sender can notify at most
1,000 recipients an hour, counted per notified recipient: past that the call
answers 429 with a message and `Retry-After`, and notifies nobody.

A push reads "<sender> pinged you", then what it is about, then the body: on
iOS the entity's name is the subtitle, and Android, which has no subtitle,
titles it "<sender> pinged you — <entity>". A browser alert is titled like
Android; the macOS app shows "<sender> pinged you" with the entity beneath,
like iOS. An email digest lists it as "<sender> pinged you — <entity>" over
the body. The sender is the agent (its name and avatar as they were
when sent), else the sending user by the local part of their email, as other
pushes name people; a ping to oneself without an agent reads "You pinged
yourself". The entity's name is taken when the ping is sent, from the
recipients' own inbox listing: `#name` for a public or team channel, an
email's subject, an item's name. A direct message has no name that reads the
same to both sides, so its push has no subtitle.

A link must be something the Notifications view lists, or the ping would be
delivered and never shown. The service takes the allowed kinds from the
inbox's `CANDIDATE_TYPES` and refuses the rest (routines, databases, forms)
with 400. Each recipient (the sender, for a ping to oneself) then gets it only
if their own inbox would list it: the service runs the inbox's candidate query
for them on the primary database, with their team, the link probed as if a
notification about it were pending, through the inbox's own filter and
hydration. Anyone it would leave out is skipped with reason `not_listed`:
access only through a link share or an attachment, a deleted entity, an
unlisted or hidden session (a routine's runs, unless the routine lists them,
or a thread session the recipient does not follow; see
[Agent sessions](#agent-sessions)), mail that is not the recipient's own Signal inbox mail (so only
the thread's owner gets pings about it), and a calendar event they neither own
nor see through a linked inbox. Snippets pass: the inbox lists them, though
Home does not.

Each person receives at most 60 pings an hour from others, from all senders
together; past that they are skipped with reason `recipient_limit` and the
others still get it. Pings to oneself are not counted, so a person's own
routines and agents always get through.

In the unified Notifications view a ping joins the row its
entity already has, stacked with what is there, and its badge is the icon of
that entity (a task's, a document's, a channel's, an email's):

| Linked entity | Row it joins |
| --- | --- |
| Document, task, folder, project, company, contact | The entity's comments row |
| Channel | The channel's row |
| Channel message | That message's thread row |
| Email thread | The email's row, which stays unread until the ping is seen |
| Calendar event | The event's row |
| Chat, agent session | The agent row |

The card names the sender ("Scout pinged you"), then the entity, then the
body. A ping people send themselves without an agent reads "You pinged
yourself". Home shows it the same way, under the entity's icon. Clicking the
row opens the entity; a ping on a channel message opens the channel at that
message.

Verify from an agent session: ask the agent to ping you and two teammates
about a task, one who can open it and one who cannot. You and the teammate
with access each get a row on that task reading "<agent> pinged you", the
task's name and the body, with the task icon as its badge, and a desktop alert
from "<agent> pinged you" about the task; clicking the row opens the task.
The agent's result lists the other teammate under `skipped` (`no_access`),
and they receive nothing. Someone who has only the task's public link is
skipped as `not_listed`.

## Notification sounds

**Settings → Notifications → Sounds** turns on an in-app sound for incoming
notifications. It is off by default and saved per person on each device
(user-scoped localStorage), so a laptop and a phone choose separately. The
volume slider appears when notification sounds or Call sounds are on. Turning
notification sounds on reveals one row per type (Messages, Mentions, Thread
replies, Email, Meetings & reminders, Tasks, AI & agents, Everything else), each
with its own on/off switch, sound picker, and play button. Picking a sound
previews it. Email, AI & agents, and Everything else start off.
Channel join requests use Everything else, alongside sharing and invitations.

**Call sounds** is a separate, default-on toggle with Join and Leave preview
buttons. Browser calls use fixed ascending/descending cues for deliberate
participation changes, including your own. They share this volume and quiet
hours but do not require notification sounds to be on. See
[join and leave sounds](calls.md#join-and-leave-sounds) for recovery and platform
limits.

Sounds are synthesized with Web Audio (`features/notification-sounds`); there
are no audio files. Event types map to rows in `core/categories.ts`; a new
backend event type stays quiet until it is mapped there. Incoming calls keep
their own ring and never use these sounds. Only unseen notifications play,
notifications within 1.5 s of a sound share it, and only the Macro tab the
person last focused or touched plays, so several tabs ding once. Closing that
tab hands sound back to the others until one is focused. Mouse, touch, Enter,
and Space activation unlock audio only while notification sounds are on for
this person on this device; turning them on unlocks within that tap, and a
change saved in another tab applies here too. With sounds off, taps start no
audio at all; a preview plays, then lets audio suspend. Audio also suspends
while the page is hidden (another app or tab, the iOS app in the background)
once the last cue ends, and resumes for the next sound or tap. A cue that
cannot resume audio within 250 ms stays silent rather than playing on a later
gesture. Notification sounds use the system-default output; call cues follow
the selected call speaker.

When Macro plays a sound for a notification, its browser or macOS alert is
sent silent so the person hears one sound. macOS builds older than the
`silent` argument on `send_macos_notification` ignore it and still play the
system sound.

**Settings → Notifications → Quiet hours** silences those sounds and skips
desktop and browser alerts on a weekly schedule. It is off until turned on,
then covers every day from 10:00 PM to 8:00 AM in the device's time zone. The
person picks the days, the start and end, and the time zone. A later start
runs through midnight, and the window is the clock time on each selected day,
so Tuesday morning is quiet only when Tuesday is selected. An equal start and
end covers no time. Incoming calls still ring and still show an alert. Inbox
items still arrive. The schedule is saved on this device with the sound
settings, so a phone and a computer can differ. A sound preview still plays.
Mobile push sent while the app is not open is unchanged.

The backend-free desktop/phone regression drives the real settings section,
persistence, previews, and delivery through a stand-in notification feed:
`bunx playwright test --config src/features/notification-sounds/browser-test/playwright.config.ts`
(from `apps/web`). It also checks that taps start no `AudioContext` while
sounds are off, that one runs once they are on, and that it suspends while
the page is hidden and when a stand-in call ends. To check real delivery, turn sounds on, click anywhere in
Macro, and trigger a mention from another session; then turn Mentions off and
check that the next mention is quiet.


Password access requests can be grouped under the current team. These are
notification-only groups: a card or stack notification opens its requested
item in Passwords, with no separate Team page or generic preview. The group
is hidden while Passwords or the current team is unavailable, when Passwords
is disabled, or when its request does not belong to the current team. A
change to the viewer's CRM email sharing (a teammate merged companies their
rules named) is also filed under the team: its notices stack on one row under
Email that opens Settings → CRM, shown whatever Passwords' state. Other
notification groups keep their existing navigation.

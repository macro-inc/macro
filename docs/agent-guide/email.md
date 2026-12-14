# Email

## Translate an email

With `enable-message-translation` enabled, each expanded email item shows a
**Translate** icon immediately to the left of its Reply and Forward buttons,
with the same button and icon size. Eligible actions stay visible on desktop and
touch. Each item translates independently; this is not a whole-thread action.
The browser detects the language of the email's visible prose (signatures,
quoted history and code excluded) in idle time and shows the button only when it
differs from the viewer's interface language, as for channel messages. Content
the model finds already in that language stays original with a toast.
Calendar invitations offer translation only while **View original email** is open;
closing that disclosure restores the original body and removes its header action.

Press Translate: a spinner indicates work, and long emails fill in batch by
batch. Prose and link labels translate; images, link destinations, and layout
stay original. Signatures and quoted history are excluded even when expanded.
The accented **Show original** button renders the original input again.
HTML translations pass through the normal email renderer; they never mutate the
live shadow DOM. Replies, forwards,
and stored email remain unchanged. An invalid block stays original while valid
neighbours translate; a failed request restores the body and shows a toast.

Verify HTML, plain-text, and Macro-authored messages at desktop and 390px touch
widths. Check an image and a link before and after translating and restoring.
Expand quoted text, change the interface language, and leave the thread during a
request: replacement bodies must not receive stale translations. With the flag
off, ordinary rendering and actions remain unchanged.

Email paints its touch top fade within the email-list pane only. Above 720px on touch, the list stays left of an empty or selected reading pane. Show sidebar opens mailbox navigation in a sheet that slides over the email list.

Fold with a thread open to verify the same thread and its draft stay mounted.
The thread fills the pane and its top-left Back button returns to the current
mailbox and filter. Drag right from the left edge of the thread body to reveal
the same list underneath. Cancel the drag to return to the thread, or complete
it to return to the list.
Unfolding before going back restores the side-by-side reading pane.
On desktop, a thread's Back arrow and Escape step back to whatever the split
showed before it (Search, Home, a document), as the split's Back does; for a
thread reached from Mail, they open the Mail list (`threadBackStepsThroughHistory`).
On a phone, Search opens a mail as the email block (`/app/email/<id>`), whose
Back returns to Search. A thread is reached from Mail when Mail's list opened it
(`openedFromList`, kept on the thread's history entry as
`email.listOpenedThread` because the reading pane's cursor replaces Mail's
entry), when entering Mail (the rail, <kbd>g</kbd> <kbd>e</kbd>, the phone
dock) brings back the thread Mail was left on (`resumedMailEntryState` marks
the resumed entry, whatever opened the thread first), or when Mail or nothing
came before it (in the native app, the pane behind it). Only such a thread
walks Mail's list: <kbd>j</kbd>/<kbd>k</kbd>, the
up and down controls, the next thread after Done or a reminder, and the row an
undone Trash returns to; its Trash, Mark unread and a send queued offline return
to the Mail list. Any other thread, such as one opened from Search, has none of
these, as a task opened from Search has none, and those exits step back instead.

## Thread order

With **Recent first** (Settings → Email → Display options → Thread order) a
thread lists its newest message at the top, under the subject, and the oldest
at the bottom, with the hidden-messages row just above the oldest. The thread
opens at the top and never scrolls itself to a message. Everything else keeps
time order: which messages hide, expand, or count as the last (the desktop
reply box stays in the newest card, now at the top). Arrow keys follow the
shown order, and older pages load as the list nears its bottom instead of its
top. New mail joins at the top.

## Thread motion

Message cards animate their height when expanding or collapsing a message or
its inline reply draft. Hidden messages unfold with the shared collapse
transition. Check repeated toggles during motion: the card should continue from
its visible height and settle to natural sizing, with no clipped editor or
attachments. Resizing the viewport and enabling reduced motion should settle
immediately, and so does the fold a send causes in the cards above the sent
reply, so Reply... clicked right after Send lands; cards the send leaves open
still move when the reader folds them later. Touch replies keep their existing
drawer behavior.

A message with a reply in progress opens expanded. The reader can still fold it:
a click on its header outside its buttons, `O`, or `Escape`. The reply stays
under the folded row: on desktop the reply box, open or saved, with its text,
and on touch devices the saved reply's Draft row. A fold the thread makes
after a send below the message closes the reply as before. Clicks and Enter in that
reply never unfold the message. The Reply… bar and the touch Draft reply button
show only while the message is expanded. A saved reply sent without an edit
closes once, as a typed one does: Send makes the box the draft's, as an edit,
a send time or the touch Back does, so the copy the send saves first never
remounts it.

An open thread keeps the layout it opened with: each message's default
expansion is decided the first time the thread shows it (expanded if it was the
newest or unread then, or arrived after the thread opened), so later reads
never fold a card the reader already sees. The newest message is always
expanded, and one that becomes the newest (the newer one was deleted) stays
expanded. Opening a thread marks its mail read before a cached copy's missing
messages load, so arrivals are expanded whatever their read state. Mail that
lands in it (its `new_email` notification reads the thread again) joins below,
expanded, without collapsing the message being read, folding it into the
hidden run or changing the hidden count. A reply sent from the thread joins
below too and, as before, folds the cards the reader had seen above it; the
thread knows it by the ids of this device's sends (`sends`, each send's draft
handles and server id together), so mail the reader sent from another client
or address folds nothing, and mail shown while a reply was being confirmed
stays open when the server's copy replaces it. A reply box open at
the bottom stays on the message it answers, keeping its focus and text, and the
new message gets its own Reply buttons. That holds for a reply on your own sent
reply when the server's copy takes its place under another id: each card, and
the reply box under it, is keyed by the first id the thread showed among a
send's ids (`messages.cardKey`). Reply checks follow a message to the copy
shown in its place (`messages.shownAs`, `messages.sameMessage`), within one
send only: a box opened on a reply that is then undone doesn't follow it to a
new id when it is sent again, and while both copies show only the first has
the box or the draft. The box saves and sends to the id its
card shows now. The messages that were unread when the
thread opened stay expanded and keep the hidden run open.

Mail that arrives unread while the thread is open is marked read once its card
is on screen, with the channel's message read visibility: inside the thread's
scroll area, in a foreground tab, clear of the floating header and reply
buttons on touch, and not in a pane an agent opened (`primitives/arrival-reads.ts`,
`markArrivalSeen` in `thread-read-adapter.ts`). It follows "Mark as read when
opened" as the thread opened, and stops once the reader marks the thread unread
in it. Each arrival is marked once, by its own card: a card already read that
stays on screen doesn't mark mail landing below it. The thread's notifications
are marked read whatever the setting, as opening it marks them, and wait while
an arrival is still below the visible area. The mark is thread-level (with the
messages when the thread reads unread), so mail shown together is marked
together, and marking a later arrival also reads mail the reader marked unread
in another view, as reopening the thread would. Mail the thread opened with
keeps what opening did. The `new-mail` browser fixture
(`?unread`, `window.arrivalsSeen`) checks a background tab, mail below the
visible area, and mail unread at open.

Marking an unread thread read also brings back its messages' read flags
from the primary after the write. The open detail queues the read flags for
the unread cards it already showed, so opening the thread again can fold
earlier messages even while the mark's response is in flight. The first
detail keeps its opening layout. To check on a local stack, open a long
thread, scroll into its newest message, and deliver a reply into it through the
Gmail or Outlook emulator (`POST /_emulator/mailboxes/{email}/messages` with
`in_reply_to`): the new card appears below and nothing above it moves. Deliver
two more while on the list, then open the thread: the cards its cached copy
first shows stay as they are, and the two new messages appear below them,
expanded.

## Email reminder delivery

An email snooze returns its original conversation to the inbox and adds a
notification to that email row in Home. It has no separate reminder toast or
detail view. See [Email reminders](reminders.md#delivery-and-undo).

## Connecting an inbox

Entry points: **Connect email** in Email or Home (a fresh account shows
**Connect your email**, or offers the verified sign-in address with **Use a
different account** beside it), the provider rows in **Settings → Email**, and
the Gmail, Outlook and IMAP / SMTP rows in **Settings → Integrations**.
Onboarding keeps its Google and Microsoft actions; a suggested IMAP inbox is an
additional choice in the same outlined button style.

The provider chooser opens immediately and stays open while the list reloads,
including while provider availability is still loading. Gmail, Google
Workspace and enabled Outlook connections use provider consent. When
availability succeeds with one consent provider and no IMAP choice, consent
starts directly. If providers cannot load, **Try again** retries the read and
never starts a provider automatically. Calendar connections never offer IMAP.
On phones the chooser is the standard drawer with **Cancel** pinned in its
footer. Choose a provider or Cancel; closing the owning view ends the dialog.

Selecting **Other** replaces the chooser with the IMAP form
once the form is ready. The form shows the signed-in address and discovers its
servers. For Google- and Microsoft-hosted mailboxes it offers consent first
when available, passing that address as the sign-in hint; **Use an app password
instead** stays available. Known custom Google Workspace and Microsoft 365
domains use domain-only MX hints, unknown hosts keep the chooser, and hints
never bypass the enrollment availability policy. Fastmail opens the password
form directly.

The default form is the address, a card naming the provider and the
**Incoming** and **Outgoing** servers Macro will sign in to, one **Password or
app password** field, and **Your name** (prefilled from the profile, shown to
recipients, absent on a reconnect). Choosing **Connect inbox** with those
servers shown confirms them (there is no separate trust step). The card's caret
button, named **Server settings**, expands the incoming and outgoing server
name, port (SSL/TLS or STARTTLS, named in the value and the menu) and username,
and **Use a separate outgoing password**; with no servers found the card is
titled **Mail servers** and starts open. Changing a server setting clears typed
passwords. **Create an app password** under the password field opens the
provider's page through the app's external-link opener. Passwords use the
shared masked input with autocomplete off, the form excludes analytics capture,
and passwords clear after every attempt while the server settings stay.

During verification **Connect inbox** keeps its place and width with a loading
indicator, as **Continue** does while servers are looked up. A rejected sign-in
marks the password field and shows **Sign-in was rejected. Check your username
and app password.** under it; a failed lookup shows under the address with
**Try again**; DNS, TCP, TLS and timeout failures show their own guidance in a
box at the end of the form instead of blaming the password. A retry after an ambiguous failure reuses the
original request id: an in-progress promotion stays retryable, and a completed
one returns the same inbox without probing credentials again. Check idle,
checking, refusal and retry on desktop and phone: error copy wraps without
clipping, and phones keep the actions pinned outside the scroll body.

Keep the inbox open after connecting a test account with existing mail: it
shows **Syncing your inbox**, then imported rows without a reload. Deliver
another message after the import, with and without signal notifications, and
check it appears in the unchanged open inbox, including mail delivered between a
completed scan and IDLE setup. Only Inbox is IDLE-watched; other folders follow
the periodic poll.

### Settings → Email

Removing an owned inbox keeps its row visible as **Removing…** until background
deletion finishes. Its actions disappear, Mail lists it as disabled, and sender
and other inbox pickers exclude it. Only the tab that successfully started the
removal shows the completion toast, once; other tabs update their lists silently.
While an owned inbox is removing, the open links query also checks every 30
seconds so a missed completion event does not leave the row stuck. Recovery
checks stop when no owned removal remains; shared removals do not start them.
When a read confirms completion, it drains any older account-catalog request
and then reads Mail's catalog afresh, so an earlier response cannot keep the row.
Reloading that tab or changing sign-in drops the pending notice. Removing a
delegated inbox still drops its row and shows its immediate confirmation.
In the initiating session, a successful owned removal stays disabled even if
an older server or cached catalog does not yet report its removal state. If
the sender disappears while Send is saving the draft, the composer preserves
the text, stops that send and asks the person to reconnect it to send the draft;
it never substitutes another connected inbox.
The original sender stays selected even when it was chosen implicitly. A saved
draft whose inbox is unavailable keeps the existing sender-switch restriction:
reconnect its original inbox before changing its sender. Its text remains intact.
Edits made after Send is refused still save locally under that original inbox,
even when another connected inbox has become primary. This also applies before
the first Send: the first autosave retains the inbox and sender address together;
a disconnected sender never takes its address from another usable inbox.

Each inbox row shows import progress and **Reconnect** when sign-in is needed;
a delegate of an IMAP inbox sees **Ask the inbox owner to reconnect.** instead,
because the password is the owner's. When **Force sync** meets provider pacing
it shows **Paused by your provider until** with the localized time, not that a
resync started; reconnecting preserves that wait. If Macro can't read the saved
password, the row says so and asks to reconnect; any other mailbox issue says
Macro keeps retrying and to reconnect if it continues. **N messages could not be
read** counts messages whose headers later full scans keep retrying; it is not a
sign-in problem, so never reconnect automatically.

An owned IMAP inbox has a gear button, **Mailbox settings**. The dialog shows
the address with **Reconnect**, both servers on one line, the provider's setup
link, and **Folders**. Each folder is one row: its name, a status line, a
**Sync** checkbox, and a menu whose **Role** choices start at **Automatic**.
Inbox is always synced and keeps its role. Server Drafts are labelled as not
synced to Macro, have no Sync checkbox and never count towards the notice about
included folders outside the latest sync; other omitted folders show **Outside
the latest sync**. **Save settings** applies changes; a conflicting save reloads
the settings and asks to save again. **Reconnect** opens the IMAP form for the
same inbox with its saved servers and empty passwords; when the saved settings
can't be read it opens blank server fields instead of creating another link.
Test with synthetic credentials only.

The chooser, the IMAP form, Mailbox settings and the Email empty states use the
interface language; the rest of **Settings → Email** is still English.

## Account changes

Channel and connected-inbox metadata belongs to the signed-in viewer. During a
replacement login the shell may retain its previous identity, but these source
lists wait for fresh authentication. A delayed list response, signature save, or
inbox-removal rollback must not populate the replacement account. Check this on
desktop and phone. Published DM labels and inbox exclusions must stay with the
new account after old responses arrive.

## Email — `/app/component/mail`

Newly fetched mail, including calendar invitations, stays visible while local
cache metadata loads. To check this transition, return to Inbox repeatedly and
trigger a background cache refresh: rows should not disappear and return. A
confirmed archive still removes its row. Cached pagination preserves its position
while those server-confirmed rows load their canonical previews.

An IMAP original-source or attachment download above the supported size returns
**This message is too large to open in Macro (over 25 MB).** It is a permanent
content limit, not a temporary server failure. A busy ordinary email mutation
waits for the suggested delay (at most five seconds) and retries once, then
reports **Mailbox is busy, try again.** Sending is excluded from this retry;
follow the existing accepted/failed/unconfirmed delivery state instead.

Email has no Tags section in its inner sidebar. Filter by tag through
**Filters → Tags** on desktop or the mobile filter drawer; this keeps the current
mailbox tab. On All, selected tag names appear in the header and breadcrumb.
A narrow pane keeps its short `Email` or `Inbox` breadcrumb label. A tag filter
on any other tab keeps that tab's title.

Gmail and IMAP labels and Outlook categories that people made show read-only,
after a row's tags under the same limit of three, with a label icon where a tag
has its color dot. A nested Gmail label shows its own name on the row and its whole
name (`Customers / Larkspur`) on hover. Outlook and IMAP names stay whole.
Gmail's system labels and labels it hides
from the message list never show, and phone rows show neither tags nor labels.
An open thread shows them as one pill after its tags (`3 Labels`, or a sole
label's name) listing their whole names, and in a Labels section of the side
panel, which the phone's Info sheet shares. Someone a thread is shared with sees
none of the owner's labels: the server leaves out labels of inboxes the reader
doesn't own or manage. With `enable-email-label-management` on, in an owned or
managed thread, **More → Labels** opens
the inbox's user labels, including hidden ones. Check or uncheck a label to
apply or remove it for the thread. Offline changes retain their checked state
until the queued write succeeds or rolls back. The same dialog creates and deletes labels;
Gmail labels also have Rename. A label created there is applied to the
thread, as Gmail's **Label as → Create new** does. Each write busies only its
own row (`aria-busy`, a Saving… spinner): other labels, the inbox picker,
Close and Escape stay usable, and the pressed control keeps keyboard focus
(`aria-disabled`, never native `disabled`) until its form closes and hands
focus to the row. A write that fails after the dialog closed shows a toast. Deleting a label asks for confirmation and keeps
the emails. A failed write keeps the entered name for retry; an accepted change
still syncing says so and offers **Refresh labels** to reload the catalog.
Outlook category names cannot be renamed through its API. A Gmail label added,
renamed or removed in Gmail itself reaches the label list in open tabs without
a reload: the inbox sync that finds it sends `refresh_email`
(`label_catalog_updated`) to the inbox's owner and delegates, and the mounted
label readers read the catalog again through the GraphQL cache, as they do
after a gateway reconnect. Gmail pushes a notification for a label created,
renamed or deleted and records no message change for it; a push whose history
holds no message change reads the catalog at once, inside the five-minute
catalog window too (`enable-gmail-label-change-reads`, the pubsub workers'
kill switch), while pushes of mail read it once per window (or for a label
they name that Macro lacks). A notification can still be lost, or land
with mail in one history read, so a label reader turning on (opening Mail, the
Labels dialog, a `label:` search suggestion), or the tab coming back with one
on, is a look:
once the login is confirmed, the tab calls `POST /email/labels/refresh` at most
once per five minutes (again at the next look if it failed), and the server
queues a `label_catalog` inbox-sync read for each Gmail inbox the person owns
or manages whose window has passed, at most one per inbox per window
(`label_catalog_look:{link}` in Redis, given back if the read can't be queued). An Outlook category added or removed in Outlook reaches the open tabs the same way,
for the owner and delegates: the category sync (every five minutes) or the first
message read carrying a new category queues a `label_catalog_changed`
projection event, which sends `label_catalog_updated`. A label or category
created, renamed or deleted from the Labels dialog commits the same event with
its write, so the owner's other tabs and every delegate's tabs follow it too.

Mail lists can be filtered by a Gmail label or Outlook category of the
viewer's own or managed inboxes (the `Label` condition). A label in an inbox
the viewer doesn't own or manage matches nothing, shared threads included. A
big label whose mail is all old fills over several requests: a page can
arrive empty with a cursor, and the list keeps loading (a spinner, never the
empty state) until a row shows or the list ends. Filters (and the phone's
filter drawer) has a Labels group after Tags on every tab but Reminders: the
labels people made, by whole name, any of the ticked ones, each inbox's
together and marked with the inbox's avatar when there are several. A saved
view keeps them. To check a slow label, use one whose mail is months old in a
large inbox.

Full email client. Desktop groups `Signal` and `Noise` under one `Inbox` sidebar
item, with pill tabs beside the Inbox title in the content header; with the Focus
flags on, a `Focus` tab leads them. Selecting Inbox from another mailbox opens
Signal; selecting it while in Focus or Noise keeps that tab.
By default the desktop sidebar continues with `Favorites`, `Drafts`, `Sent`,
`Scheduled`, and `Reminders`, followed by **Library** (`All mail`,
`Archived`, `Shared`, `Spam`, and `Trash`), **Labels** and **Saved views**
(flagged, see [Saved email views](#saved-email-views)). Labels lists the labels
people made in the inboxes the account picker shows, a row per inbox when it
shows several, nested Gmail labels as a tree; each inbox shows eight, then
`N more`, which also holds the labels Gmail hides from its own list. It shows no
counts and is missing while there are no labels. With
`enable-email-label-management` on, a **Manage labels** button beside the
heading opens label management, and the section shows while any inbox is
connected, labels or not. The manager's inbox picker scopes every change to
the selected account. A label opens `All mail`
filtered to it alone, and the header names it; choosing the open label again
shows `All mail` without it. On phone the section comes last in the sheet. Drag
the Library, Labels or Saved views heading before or after the unnamed
Inbox/Favorites/Drafts/Sent group to change their shared local order. The unnamed group has no grip or keyboard move control.
Accounts stays pinned at the top and is not a drop target. Section order is per
account and survives reloads. `Tab`, `Shift+Tab` and `1`–`3` move between the Inbox
tabs in the header (Focus, Signal, Noise) while the keyboard is on the list or
nothing has focus, as after `Escape` closes a thread, and right after a click on
a sidebar folder or account (Inbox, after Favorites) or on Mail in the app rail.
On any control (a row's
sender name, checkbox or actions, Load more, a header button), in the search
field, in an open thread, and in another mailbox, whose header has no tabs,
`Tab` is browser focus order. Leaving the
search field (`Escape`, `ArrowDown`, `Enter`, or picking a recent search)
hands the keyboard to the view; a search shows no tabs, so `Tab` and `1`–`3`
switch them again once it closes. `j`/`k`, `e` and `Cmd+K` keep working after
a click on Saved views' `+` or Create view, and after the Save view or routine
suggestions dialog closes, which hands focus back to the button that opened
it, or to Mail's split when the empty list's Create view has gone; `Enter` on
a focused button presses it. Moving the highlight (`j`/`k`, the arrows, Home,
End) from a button a click left focused, such as a sidebar folder or the
header's Filter after its menu closes, brings the keyboard back to the list, so
`Enter` then opens the highlighted thread.
Calendar mail
remains available through
the calendar filter and existing Calendar route. Touch shows the same Inbox
pills as desktop: Signal and Noise, with Focus first when enabled. Other
mailboxes show their current name instead of a strip of every mailbox; use the
sidebar to switch destinations.
The top of Signal shows a pinned **Learn how to use Macro Mail** row
(`TutorialRow` from `features/video-tutorials`, shared by every block). No block shows a tutorial entry on a touch device (`isTouchDevice()`: phones,
tablets and the native iOS and Android apps), so they never load a tutorial video. Clicking it opens the tutorial video in a dialog at 80% of
the window that never autoplays: the play pill
(play disc, then the presenter's photo and name over "Watch demo · 1:27")
starts it and brings up the native controls. When it ends, the last frame dims under a shelf, "More videos from Macro", of the other tutorials (each block's nav icon on a pastel tile with its length); a card switches the dialog to that video, paused, and Replay or a click on the frame restarts it. Under the video, three Macro team faces (stacked like a block's live viewers) and "Have questions about Macro Mail? **Talk to us in your support channel →**" open the person's own `Macro Support x …` channel and close the dialog; the line is left out when they own no such channel. The row's X (on hover or keyboard
focus) hides it on that device for good (`localStorage`
`email-tutorial-row-dismissed`). Closing the video (Escape or its X) puts the keyboard back on the entry that opened it, unless the support link closed it; dismissing any tutorial entry from the keyboard moves it to the next tutorial in a sidebar group, else the list beside the entry, else the view around it, while a mouse dismissal leaves it where it was. It is outside the virtualized rows, so list
keyboard focus skips it.
Compose via the `Email` button (or `Create` → `Email E`); without an inbox it
shows the connect choices in [Connecting an inbox](#connecting-an-inbox). Most functionality needs a connected account. Search is `Ctrl+F` within the surface: it focuses the list header's search field, and when a thread or a new email has replaced the list it is left to the browser's find. Outside a text field, `/` opens the app's Search view from Email in every state, as in every other view. The Email sidebar has no search field. The search field takes Gmail-style operators as typed text (`subject:lunch`, `from:ana`, `is:unread`, `has:attachment`, `after:2025/01/31`, `newer_than:1m`, `-in:inbox`), which the search service reads; the list in `crates/search/search_service/AGENTS.md` is the reference.

Email search covers all mail from every tab ("Search all mail"), as the All
tab lists it, except Spam and Trash, which the search index leaves out (they
have no search field). `in:trash` and `in:spam` in the field find nothing: the
empty state reads "Search doesn't reach Trash" (or Spam) with an Open Trash
(or Open Spam) action that switches to that tab. The tab you search from does not narrow it: a search
from the Inbox finds archived and Noise mail too, and Focus, Scheduled and
Reminders list the search's results while it runs. The Filters menu, the inbox
picker, an alias and an open saved view's conditions still apply. To narrow a
search to one view, type `in:<view>` anywhere in it: `in:inbox` (still in the
inbox: Focus, Signal and Noise), `in:focus`, `in:signal`, `in:noise`,
`in:favorites`, `in:sent`, `in:drafts`, `in:calendar`, `in:shared` or
`in:archived`. Each matches what that list shows, applied by the search service
before paging (Focus and Favorites by their thread ids); the last one typed
wins, and any other `in:` (`in:travel`) goes to the search service, which
reads it as a label or tag name. An operator still being typed (`in:se`,
`-in:se`, `is:un`, `subject:`, `after:2026/06`) is left out of the words; a
date that can no longer become one (`after:2026/13/01`) is searched as a word,
as the service reads it. Picking a tab while a search runs narrows it to that
tab's view and keeps the words (All mail goes back to all mail, the sidebar's
Inbox gives `in:inbox`); Scheduled, Reminders, Spam and Trash, which the index
has no view of, end the search, and so does any tab picked before a word is
typed. While a search runs, the sidebar and the header show the view its `in:`
filter names (the header says Focus, and the sidebar selects Inbox, for
`in:focus`); a search with no `in:` selects nothing, and the header says
Search. The Focus, Signal and Noise tabs never show while the field is open,
empty or not, on desktop or phone; closing it brings them back on the tab that
was open. Open and empty, the field leaves that tab's rows on screen, while
the desktop header says Search and the sidebar selects nothing. Text with no
words yet (`in:`, `in:se`, or a view alone such as `in:focus`) runs no search
of its own: the list, header and sidebar stay on the last search that had
words, or, when there was none (the text was pasted), the open view's rows
stay under Search. Check from Inbox with a
term that only Noise or archived mail holds, then the same term with each
`in:`, then pick Sent and All mail in the sidebar while it runs; then type
`in`, `in:`, pick Focus and type a word, clear the field, and close it.

### Wide search (flagged)

With `enable-email-wide-search` on (on in dev), opening search on desktop
widens the field across the list header; Filters, the view actions and New are
hidden until the search is closed (the X, or `Escape` on an empty field;
`Escape` in the list keeps it). Results still update as you type. While a new query
loads, the rows already on screen stay, dimmed, instead of a blank list and a
spinner. Once its own results arrive, a new search starts at the top of the list,
wherever the list was scrolled. With the field focused, up to five recent searches containing the
typed text are listed above the results: `ArrowDown` walks them before it
reaches the results, `ArrowUp` from the field goes round to the last row and
from the first row back to the field (as in Search, so the cursor stays where
it is; on a phone with a hardware keyboard too, and an arrow with a modifier
stays the field's), and `Enter` or a click runs one and moves to its first
result. A search is remembered, with its `in:` filter, once the person settles
on it: `Enter` (the phone's Search key too), a picked recent search, opening a
thread from its results, or leaving the field with that search's own results on
screen. Leaving before they arrive, another window or app taking the focus, or
leaving on a last word the field offers to finish as an operator (`bef` for
`before:`) remembers nothing; an
operator still being typed is left out of what is remembered. A remembered
search drops the earlier ones it starts with (`bud` once `budget` is), and at
most eight are kept per person, in this browser only and not per inbox. Typing `in:` lists the views instead (only those the person has, so
Focus only with its flag), narrowed as the name is typed, and `-in:` lists the
views a search can leave out, then the labels and tags whose names hold what
follows `in:` (not one that reads as a view, such as Archive, which
`label:` still offers); `Enter` or a click finishes the `in:` where it was
typed, and the keyboard stays in the field. Two or more letters of an
operator's name list that operator above the recent searches (`su` gives
`subject:`, `-fr` gives `-from:`); `is:` and `has:` list their values;
`from:`, `to:`, `cc:` and `bcc:` list the people matching what follows,
with `from:` and `to:` suggesting correspondents from the person's indexed mail
(including automated and received-only addresses such as `receipts@`,
`updates@`, `support@`, and `noreply@` that are not stored in contacts) ahead of
local people ranked with the composer's email frecency and local-part rules,
while `cc:` and `bcc:` keep local people alone (automated addresses included),
and finish with their address; `label:` lists the person's tags and their inboxes' own
labels (not system labels such as Inbox), quoting a name with a space and
writing it without its own double quotes, as the search matches it (a tag
named Q3 "Plan" finishes as `label:"Q3 Plan"`); a name an emoji alone makes
(`label:🔥`, `in:🔥`) is an operator too.
A plain word that stands for a filter offers it as the first row
(`unread`, `starred`, `attachment`, `today`, `this week`, and `sent` beside
other words, since a view alone searches nothing), and a word of three or
more letters that starts part of someone's name, accents aside, offers mail
from them and to them; picking either replaces the word with the operator,
and `Enter` still searches the word as typed. While the field is open, an
info button beside the **Search** title lists nine operators with what each
finds when hovered, and **All search operators** (or pressing the button)
opens the operator list on the docs site's Search page; a press keeps the
focus in the field, since an empty one closes on blur.
People and labels are read only while the field has focus and such an
operator is typed (people also for a plain word of three letters or more). Picking one finishes it the same way. A row is the
filter's text, drawn as an operator, with a few words beside it only when
they say something the text does not (`to:` also covers Cc and Bcc;
`after:` counts its day, `before:` does not). A row a plain word offers
instead names what it finds, with its operator beside it to learn. Typing changes the rows, so it
also clears the row the arrow keys picked out. Operators stay ordinary text (caret,
selection, `Backspace`, paste), and every one the search service would read,
once complete and valid (`in:sent`, `subject:"team lunch"`, `-from:ana`,
`newer_than:7d`, `in:travel`), is drawn as an operator token: accent ink on a
faint accent tint, while one still being typed (`in:se`, `is:un`) or invalid
(`is:important`, `-in:signal`) stays plain. Delete an `in:` like any text to
search all mail again. Dates are read in the browser's time zone, which every
web search sends (a browser that cannot tell its zone sends none, and the
service reads dates in UTC). Recent searches draw their operators the same
way. Rows of a search that can reach archived
mail (no filter, or a view other than the inbox ones and Archived) say
`Archived` on archived threads; a thread of only sent mail or drafts was never
in the inbox and gets no label. Check with a slow search
that rows never blank between two queries, that switching tabs never shows
the previous tab's rows, and that with the flag off the compact field and the
spinner are unchanged.

On a phone (and any touch device) the same flag adds a search pill to Email's
pill row, after Show sidebar and before Filters. Tapping it opens Email's search page: the
field and **Cancel** replace the pills in the header, the keyboard comes up in
the tap, recent searches (or, while `in:` is typed, the views) are listed while
the field has focus, a picked view becomes the same chip without its switch
menu and keeps the keyboard up, and the list
below shows the results as ordinary email rows, updating as you type and
keeping the previous rows dimmed while a new query loads. The keyboard's Search
key drops the keyboard to show the results; the field's X clears the text and
keeps the keyboard, and while the field is empty an info button in its place
opens a **Search tips** sheet with the same operator list; Cancel clears the
search and returns to the mailbox. Android Back (or `Escape` from a hardware
keyboard) returns to the mailbox too but keeps what was typed: the next
opening of the search page shows it again, selected, so typing replaces it
(`createMobileListSearch`'s `leave`). Opening a result and coming back returns to the search page with
its results. If the flag turns off, the tab changes to one that cannot be
searched, or a view is picked before a word is typed while the page is open,
the page closes and its search ends. The
dock's app-wide search is unchanged. Check at 390px with touch
emulation: the pill row scrolls, so the search pill can start off screen on a
tab far to the right.

Mail-client keys work in the list, the reading pane, and the open thread while
Email is focused: `s` star and `z` undo the last action. `g` then a letter
keeps its app-wide meaning inside Email too ([navigation](navigation.md)):
`g e` opens Email on Signal and `g s` on Sent from any view, as long as no
editor or input (Email search included) has focus; other mailboxes are in the
sidebar. `Escape` in a
list clears a selection, then closes a search field left open with nothing
typed (`closeSearchField`), and with neither returns to Signal unless a
search is on: no `Escape` clears a typed search, which only the field's X
ends; in the reading pane it first hands the keyboard back
to the list. From the search field, `ArrowDown` or `Enter` moves to the first
result and `Escape` leaves the field with the search kept (see
[list search keys](navigation.md)). `?` lists every shortcut for the focused
view. `Shift+M` mutes the selected rows or the open thread, and `S` and
`Shift+M` also work on a thread opened in its own split. In a thread, `O` opens
or closes the selected message (the latest when none is selected), `Shift+O`
opens every message including the collapsed middle run, `N`/`P` step
messages like the arrows but pass over an open reply (only the arrows stop
in it), and `Escape` closes the selected message if it is open, else
unselects it. A clicked message takes the focus outline; once the arrows,
`N`/`P` or `Escape` move or clear the selection, the keyboard goes back to
the thread, so no card keeps an outline the selection has left and `R` then
answers the newest message. `Space`/`Shift+Space` page the thread down and
up by about a screen from wherever the keyboard is in it (a focused button
keeps its own Space, and fields and the reply composer type it). `B` in an
open thread, or `Create event` in its title menu, opens the event composer with the subject as the title and every
From, To and Cc address except the viewer's as guests (Bcc and drafts are left
out); both are hidden while the calendar is off. With `enable-universal-input`
on, the composer also sends the subject and latest message to
`/universal_input/extract` (`intent: 'calendar'`, the Cmd+K event extractor)
and, while a small spinner shows left of Cancel (left of Create event on phones),
fills in
the suggested title, time, location and repeat rule. Suggestions that arrive after
any edit are dropped. The desktop reply and standalone composers have the same
action as a calendar button between attach and the schedule clock (tooltip
`Create event` and `B`; in the standalone composer `B` works while focus is
outside the editor, as in a reply it works from the thread). It uses the draft instead: subject, To
and Cc as guests, and the written text (with the replied-to message in a
reply) for extraction. The button is accented while the written text, above
any quoted thread, pairs a meeting word with a time (`proposesMeeting` in
`email-compose/core/meeting-intent.ts`, a keyword heuristic until a classifier
replaces it). `Cmd+Up`/`Cmd+Down` jump to either end of a list.
In every composer `Cmd+Shift+.`, `Cmd+Shift+,` and `Cmd+Shift+D` discard the
draft exactly like its trash button, `Cmd+Shift+U` opens the attach picker, and
`Cmd+Shift+X`, `7`, `8` and `9` apply strikethrough, numbered list, bulleted
list and quote. Check discard from both a reply (the reply closes) and
standalone compose (the view goes back), with focus in the body. The same
three keys discard the drafts on the focused or selected rows of a list (Email
or a soup view) that carry the Draft badge. The thread keeps its row and its
place, even though its sort time falls back to the last real message, until
the tab, filters, or sort change; only the badge and preview change back to
that message. Check it on a reply draft in All: the row must not move.
On a phone the same trash button sits first in the composer's header (Delete
draft, or Discard for a reply not saved yet; a new email's header leaves it out
while the draft is scheduled, so the schedule summary keeps its room), and a
draft row's long-press sheet, like the desktop right-click menu, lists Discard
draft just above Delete. A row in Scheduled offers no Discard draft until its
schedule is cancelled.
From the list and from the composer alike, a discarded draft leaves Drafts (or
drops its badge elsewhere) as the delete is queued, before the server answers;
check it with a draft written on this device, whose client handle differs from
its server ID.

Star and mute feedback reports what happened to the write. A star queued
while offline toasts that it is waiting to sync (for example `Added to favorites,
waiting to sync`) rather than confirming it. A mute fails offline with an error
toast and rolls back instead of waiting for reconnect, so pressing it again works at once.

Recipient fields turn complete addresses into chips when the typed or pasted
text ends in a comma or semicolon, so `a@example.com, b@example.com,` adds both.
A person already in the field still appears among the suggestions, dimmed with
a check, and picking that row does nothing; the highlight starts on the first
row that can be picked, so Enter and Tab never remove anyone.
Remove a recipient with its chip's X or Backspace. Tab reaches the
"Remove <name>" button, and Enter or Space activates it.
Enter or a click picks the highlighted suggestion; on a complete typed address,
Enter or Tab adds that address unless an arrow key picked another row. Type,
paste, or Tab straight after picking one and check that both recipients stay
and the input is empty. With no highlighted row and no complete address (text
that matches no one, or results still loading), Tab moves on and clears the
text, as a click elsewhere does.

Outlook connections support personal Outlook.com and individual Microsoft 365
inboxes. Choose the inbox explicitly when testing mixed-provider accounts. The
same thread, search, Signal/Noise, draft, and schedule surfaces apply to both
providers. Shared/delegated Microsoft mailboxes are outside this account scope;
sharing an inbox or thread inside Macro remains available.

A Microsoft 365 tenant that lets only administrators consent sends the user
back to an `Admin approval required` dialog with `Copy admin approval link`
(a tenant-wide approval link for IT) and `Connect a different account`. The
copy action becomes available once the signed-in session and its approval link load.
Cancelling on the provider's consent screen returns to the previous view
silently. An administrator who opens the approval link returns to
`Approved. Try connecting again.` with the connect dialog open. On native
mobile the approval dialog is not shown; connect from the web app instead.

For Outlook writes, distinguish acceptance from provider confirmation. Thread
organization notices and inbox settings show pending or failed changes; the
mark-as-read from opening a thread is announced only if it fails. Draft sync and
delivery progress is silent, as on Gmail: a composer or sent message shows a
notice only for a conflict, uncertain or rejected delivery, revoked access,
unsavable content, or an inbox move. A draft conflicts when its content was
edited in Outlook: a version the mailbox moved on its own (an add-in, a label
policy) or that Macro's own archive moved still syncs and sends, as long as Macro
recorded the content of the version it last read. Without that record (a draft
last written by an older build), any moved version conflicts. Use its recovery
actions and check the provider copy before choosing an explicit resend; a resend
in flight shows as the send button's pending state. A draft whose sync failed or could not be
confirmed (the "Draft could not be synced" banner) still sends: Send carries the
editor's latest text through the outbox. Check that it sends once, with the
latest text, and that Undo brings the draft back. A reply opened again while it is
scheduled, or while Undo takes it back, shows the message it answers folded under
the note, and sends it quoted once. A new-email draft locked by a conflict or an
unconfirmed draft or attachment write still discards from its trash and
Cmd+Shift+D; delivery in progress, unknown or rejected delivery, and revoked
access keep discard locked. Switching the sender
inbox copies the draft and attachments into the destination; wait for completion
before sending. If the copy is interrupted, use retry or keep the original.
A draft the provider could not save can still switch From, which moves it to an
inbox that may accept it; a draft with an unfinished move or a conflict stays in
its inbox until that is resolved.
With the CRM proof endpoint unavailable, a locally authored draft must still
save locally and report an offline From-inbox move without waiting for CRM proof.
A draft opened from Drafts then shows its thread in the destination inbox,
never the not-found page; a draft in compose stays open there. Keep editing
after the switch and check that no "This draft changed while saving" notice
appears. Once a new compose's first save is confirmed, the URL carries its
draft (`s0.email-compose.draft` for the first pane): reloading reopens it with
its From, including after a From switch. The draft stays in the URL across
further reloads, even while an offline edit is still queued.

Opening an attachment opens it in a split from its Drive copy (the chip shows a
spinner until the split opens, and an image or PDF starts loading as soon as
the copy is found), except a calendar file: it opens its event (see the calendar invitations section of the
calendar guide), or downloads when Macro could not read one, and creates no
Drive file. Every received attachment chip, of any file type, has a download
button joined to the filename that saves the file without opening it. Images
and videos keep their previews and get the same chip. Cloud-reference chips
stay open-only.

Imported Outlook attachments keep their provider identity, including inline
images. Cloud-reference attachment chips open the original Outlook message.
Forwarding a message with cloud references shows a notice to share those links
from Outlook; they are not downloadable files. Verify a native draft attachment
replacement, removal of the final attachment, and moving a populated folder into
and out of Deleted Items when exercising sync.

Sender names use each message's `From` display name, falling back to the
address-book name when it is absent. Multiple people or bots sending through
one address (such as GitHub notifications) retain distinct names within and
across threads. Verify in Mail and in Search with the Email filter and an empty
query: load more threads from the same address, then check that existing row
names and their hover cards do not change. Repeat with a text query to exercise
the search-service results.

Hovering a sender's name in a Mail row or a collapsed thread message shows the
sender's card. Clicking the name, or anywhere else on the row, opens that email
or message; clicking inside the card (its actions, padding, or name) never
opens the row underneath. On touch, tapping a collapsed message's sender
picture opens the message.

`Favorites`, directly below Inbox on desktop, lists starred Macro emails across
Signal, Noise, and archived mail. It respects the selected inboxes and filters;
`in:favorites` restricts a search to favorites. Removing a star removes the row
from this view. The tab persists across reloads. The paginated
GraphQL Soup query uses `favoritesOnly: true`. Starring changes membership without
changing the list query. An `in:favorites` search resolves favorite IDs for the
search service. An empty favorites list shows `No favorite emails`.

With `enable-email-focus` on, a `Focus` tab leads the
desktop Inbox tabs and the mobile pills. It lists inbox
threads from the last 30 days that the email focus worker
(`services/email_focus_service`) classified as worth attention, including inboxes
linked to the account, newest first by the thread's latest message in either
direction, so a thread the owner replied to last sorts and dates by that reply.
Day headers group the list and stay pinned while it scrolls: Today, Yesterday,
the weekday for the rest of the last week, then the date. These are Focus's own
(`focusDateBucket`); Signal keeps the shared date sections, drops a leading
Today, and does not pin. Key
mail stays in whatever its score: mail waiting on the owner's reply, and mail from
someone the owner wrote to in the last 90 days, unless it reads as outreach or
automated. A calendar change (a reschedule, update, cancellation or proposed new
time) stays in until its event is over, or for 7 days after the notice when it is a
recurring event or no time can be read, and is the only mail with the Calendar
category in Focus. New invites and RSVP notices stay out. A calendar notice counts
only as the thread's latest message: once anyone writes after it, the thread takes
the same rules as any other. Plain mail the due-date read finds is about a meeting
leaves once the meeting's day is over for the owner, unless it names a deadline
after that day. Mail written after the meeting, such as its notes or thanks, keeps
it out, unless that mail asks the owner something or for a decision only they
can make, or the owner's own question is still waiting: then the thread is judged
on its own. Mail more than two weeks after the meeting, by the day its writer
wrote it on, is no longer about it. Once the owner has written last, the thread
leaves Focus. It comes back 3 days after their message with no answer, or on its
due day if that comes first, unless the
closing-reply check reads that message as only ending the exchange (a short
"Thanks!" or a brush-off, nothing else); a closing it misses, such as "Done, sent
it over", comes back after the wait. An answer from the other side has the thread
judged again. `Follow up`
marks only threads that came back after that wait or on their due day, whose
latest message is the owner's, and `Reply needed` only threads whose latest message
is someone else's. A thread holding only the owner's sent mail is not listed: it
has no inbox state, so Mark Done could not remove it. Each row says why it is
there with one tag pill: `Reply needed`, else `Follow up`, else its category as
`Calendar change`, `Customer`, `Teammate` or `Contact`; other categories show no
pill. When a thread's mail names an open deadline, a second pill beside it says
when: `Due today`, `Due tomorrow`, a weekday for the week ahead (`Due Fri`), or a
date (`Due Nov 12`), on either sort, with the full date in its tooltip. A date
before the viewer's local today reads `Overdue` with a warning dot and border. A
thread classified before due dates shipped shows none until new mail arrives, and
mail naming no firm date shows none. Every row also shows the 0-100 score and five
bars colored by band, red through green, on either sort, except on phones (touch
and under 640px), which leave it out so the reason and due date fit. The meter's
tooltip and label add `rising` or `falling` while a thread's
importance is moving: Jev judges per thread whether it gets more pressing or matters
less as it sits, and the read moves the score from the time of its classified
message until newer mail arrives. Threads classified before those questions stay
flat until their next message. Rows at least 45rem wide keep all of it just before
the date. Narrower Focus rows stack, on touch too, with the subject on its own line
and all of it ahead of the preview, so a narrow desktop window still shows the
meter. The desktop
header's sort dropdown (`Sort Focus`, among the view options) switches between
**Most recent**, the default, and **Importance**, which
is flat with no day headers. Touch layouts, phone or tablet, have no dropdown and
keep the saved order: Most recent, unless that browser had already saved
Importance. A saved order
that no longer exists restores as Most recent. The filter menu adds a Focus group (Reply
needed, Follow up) on this tab only and has no Read status or Done group there. The
list is one `user.emailFocus` GraphQL read filtered on the client. New mail
reaches an open Focus tab within seconds: when the worker stores a
classification it pushes `refresh_email` (`focus_updated`) to the inbox's owner
and delegates, and the tab reads the list again without a reload. A hidden tab
reads once when it next shows, and any other tab reads when Focus opens. Time
passing stores nothing and pushes nothing, so a follow-up coming due, a
calendar change whose event ends or importance moving shows at the tab's next
read. Mark
Done hides the row at once and archives the thread; Undo brings it back. The
worker classifies an inbox only while someone whose tab shows it has
`enable-email-focus` on and has used Macro in the last 7 days: its owner, or a
user it is linked to, so a mailbox you link is classified while you have the
flag even when its own account does not. Someone away for a week gets nothing
classified until they open Macro again; within about 6 minutes of that their
inboxes are backfilled as if they had just joined.
A user who joins the rollout gets a filled tab without new mail: within about
6 minutes the worker finds them (it looks at every connected inbox each minute,
evaluating the flag from definitions it polls from PostHog every 5 minutes) and
backfills their inboxes, linked ones included,
the last 3 days first, then the rest of the 30 without due dates (an older
thread gets one with its next mail). With nothing classified the tab
shows the empty state `You're caught up`, whose **See the rest of your inbox** opens Signal.
PostHog counts each visit to the tab when the server answers the read it
makes as it opens (`email_focus_tab_opened`, with the threads the list holds,
so an empty tab reads as `threads: 0`; refreshes are not counted) and each
thread opened from it by click, tap or Enter (`email_focus_thread_opened`,
with its position); a thread the reading pane opens as the keyboard cursor
moves is not counted.

`Archived`, between All mail and Shared in the desktop Library section, lists
your own archived (Mail Done) threads: the
All mailbox with Done applied, excluding threads teammates shared with you. It
respects the selected inboxes and filters, and `in:archived` finds only done
threads. Rows offer **Unarchive email**;
unarchiving removes the row at once. The tab persists across reloads. An empty
list shows `No archived email`.

A search narrowed with `in:<view>`, or by a facet, finds the threads that list
would show: `in:shared` finds threads shared with you through a grant to you, a
channel or a team, and none of your own; `in:calendar` finds only threads with
an invitation; Read status and Done filter by the thread's read and inbox
state, as the list does (Done is not the notification's state); `in:sent` finds
threads with a message you sent and `in:drafts` threads holding a draft; the
attachment filters find threads with an attachment of any selected kind on any
message. Check each with a search term that also matches threads the view
leaves out. A draft that never synced to the provider
is not in the search index, so Drafts finds it only by its subject among the
drafts this browser holds.

A thread carrying a sent file shows a muted paperclip immediately before its
date, in every list layout. Inline images (an image with a Content-ID, such as
a signature logo) and calendar invites do not count; invites keep their own row
icon. Search-service results carry no attachments, so they never show it.

On desktop, a favorited email keeps a filled, muted star just before its
timestamp. Other rows reserve only that small star slot. Hovering reveals
**Star email** (Macro favorites), **Archive email** (Mark Done, with Undo), and
**Open command menu** for that email. The star stays in place; archive and commands
replace the timestamp within its existing space. Archived rows offer
**Unarchive email**; the archive control is disabled in tabs that do not support
Mark Done. The icons also appear when a button receives keyboard focus. Clicking
an icon neither opens the thread nor applies the action to other selected rows.
On touch devices, swiping a row left marks it done and swiping right opens
**Remind me** for it; the row springs back until a time is picked. Right swipes
that start within 40px of the left edge are left to swipe-back navigation.
Search results use the same reserved column, with actions aligned to the first
line; snippets, highlighted matches, and expanded hits remain unobstructed.

When the open thread's row is trashed, the desktop reading pane follows the
list cursor to the next surviving thread, including when the row disappears
optimistically before the cursor moves. Trashing a different row leaves the
open thread in place. With no surviving row, Trash clears the reader as header
Delete does. Undo restores, focuses, and reveals the row without reopening it in the pane,
also matching header Delete. Check row-menu, selected-row, and keyboard Trash
with the reading pane enabled, then Undo.

The list holds still while mail changes under it. Scrolled down, new mail or a
thread marked done elsewhere above the viewport leaves the rows on screen where
they are; at the top, new mail appears at the top. Cache writes (the mail
backfill, read marks, thread loads) and mutation refreshes keep the list as deep
as it was loaded, and Load More keeps working while they land. Verify by
scrolling past the first 100 threads, then marking a thread done and letting new
mail arrive (locally: insert a thread and publish `email.message_received` on
`macro.email`).

New mail reaches open lists through the Soup socket whichever view is on
screen. Mail that arrives while the socket is down never reaches the cache, so
five to ten seconds after it reconnects (a laptop or phone waking, a network
change, a server restart) every open list that shows mail (Mail's lists,
Home's Noise and its Signal on touch, a customer's email) reads its first page
again; a hidden tab waits until it shows, and a list opened later reads the
server as it opens.
Verify with Mail open: go offline, close the Soup socket the way the liveness
check does (`close(4499)`), deliver mail, go back online; the mail appears
five to ten seconds after the reconnect, with no reload and without leaving
Mail.

When switching email tabs or inboxes, the list shows current-query cached results
or a row skeleton while the new results load. Active searches also hide retained
results and show the skeleton while selected tag sets are pending. Background
refreshes retain the current list.

While the search field has words the list shows only search states: no Watch
tutorial row (nor with an `in:` alone), a row skeleton while the search runs, and
`No results` when nothing matches, naming the view an `in:` filter narrowed it
to. `Load More` appears under result
rows. A page that adds no row (an alias, saved view or client-side filter drops
its hits, or the service's done check for `in:archived` read its bound of index pages
without keeping one) is read past by itself, after the first page and after each
Load More, up to five pages per load (`MAX_PAGES_PER_LOAD`). A load stops at
a new row, at the end of the results (Load More goes away), on an error, or at
that cap; one that reaches the cap without a row leaves `No matches in the next
pages. Search further`, which reads up to five more. Check with a term that
matches many inbox threads and few archived ones: every Load More adds a row,
ends the results, or ends on that label, never a click that adds nothing. To
check the tab switch,
rapidly alternate Signal, Noise, and Sent, then change inboxes; a delayed cache or
network read must not leave the old rows visible or expose their Load more action.

For native offline reads, let the GraphQL email backfill finish, block dev-service
traffic, terminate the app, and relaunch it. Open Mail and a backfilled thread:
cached rows and message bodies must remain visible while REST inbox identity and
mailbox-operation requests are pending or paused. Restore connectivity and check
that supplemental metadata appears without replacing the rows or thread body.
On the first mobile Mail visit, its filter button and Signal/Noise pills must
also appear. Navigate Home → Mail → a thread → Mail and verify those controls
survive header replacement, including with the network still blocked.
The touch pill row is contained within the email-list pane. It has an explicit
0.5rem top gutter below the safe-area boundary,
matching Drive even when Duo has no top safe-area inset.
The email list reserves the pill row and a 0.75rem gap beneath it. Email
navigation opens in a left sheet at every touch width, above the floating list
controls and app chrome. Hide sidebar sits beside Email in the sheet, and Show
sidebar precedes the filter button in the list.
Wide touch keeps the list beside an empty or selected thread preview; desktop
retains its reading-pane preference.

Opening an email shows loading while its local draft identity and thread data
resolve. Verify a cold open and switching directly between threads with delayed
cache reads: neither should flash "Sorry, an unexpected error has occurred" or
show the previous email. A failed load must still show its error and Retry action;
reconciling an already-open offline draft must preserve its composer and text.
Hold the first cache identity lookup until a received thread has loaded, then go
offline and release it: resolving the same thread ID must keep its loaded pages
and reply composer. A typed access denial or missing-thread response still takes
precedence over those retained pages; navigating elsewhere must not show them.
While a saved draft is read back, the reply area and the standalone composer
keep the composer's frame with the shared skeleton where the recipients and
text will be, never bare text. The phone composers keep their header actions,
send time control included, disabled, so the header keeps its width and Back
still closes the phone reply. A draft that cannot be
read shows "Unable to load this draft" with Retry in place of the composer.
After Retry the keyboard stays there: on the loading skeleton while the draft
reloads, then on Retry again if it fails, or in the composer once it can be
edited (the draft composer's To field, or on a phone its recipients summary
when the draft has recipients; a reply's text; a forward's To),
unless the user moved focus, pressed or typed meanwhile.
If local cache initialization fails, ordinary server threads must still load
through the session's uncached GraphQL client, including the thread being opened.
In that fallback, leave a thread open and mark it Done/Not Done from its list:
only the matching open thread refreshes through GraphQL after the committed archive
mutation, including its loaded message pages. Mark Seen/Unread and generic Soup
refreshes must not refetch open threads. Disabled/unmounted readers must not refetch.
Also delay cache initialization failure until after the first identity lookup fails:
an uncertain server route must then load and participate in archive refreshes,
while a positively identified unsynced local draft must never be sent to the server.
Keep already-resolved server aliases through that fallback. With the normalized
cache active, the shared email record updates the thread without an extra network
refresh. Neither path relies on REST thread-cache invalidation.

If a saved inbox selection references an unlinked account, successfully loading
linked accounts resets the filter to All inboxes while preserving an open or
restored thread. Check this with a stale saved scope and a thread route, including
when no linked accounts remain. Explicitly choosing another inbox or All inboxes
still closes the thread.

The new views reuse the legacy filter option rows and searchable submenus.
Their triggers are icon-only buttons matching the surrounding view controls;
Clear/Reset filters and the mobile Clear all action use destructive text styling.
Both layouts show a small accent dot beside categories with active refinements;
default All selections are not marked.
Email Read status and Done are single choices that close the menu; Has
(Starred, Calendar invite) and Attachments (PDFs, Images, Documents) take
several and stay open while you tick them. Ticked Has items all apply;
attachment kinds match any one. In Inbox,
All mail, Archived, Calendar, Favorites, Shared and saved views the server selects
matching threads first, so a page is full even when matches are rare; Sent, Drafts,
Spam and Trash still refine the rows they loaded. An inline image counts as an
image, and plain text and CSV files as documents. Tags supports search, pins selected tags first
on opening, and is omitted when no tags exist. **f** opens the filter menu.
**Calendar invite** matches meetings carried as attachments or as calendar
parts of a message, including Outlook invitations.

On Signal, Noise, All, Archived, Favorites and Calendar, Filters holds every
condition a saved view can except Subject contains, which only the Save view
dialog sets: People (search, or type an address, domain, `@domain` or website
and pick `Add “…”`; once someone is chosen, Match from toggles From/To/Cc/Bcc at
the bottom of the submenu, and the last field stays on), Tags, Importance, Read status, Done, Latest activity,
Inboxes (with two or more linked; several can be chosen, in step with the
account picker), Has and Attachments. Each tab's own restrictions show as
selected (Signal: Importance Signal and Done Not done; Favorites: Has Starred;
Archived: Done; Calendar: Has Calendar invite) and can be changed; they don't
count toward the filter badge or dots, and Clear returns to them and every
inbox. While they stand, the list uses the tab's own query; once one changes,
or a People, Subject or Latest activity condition is set, it lists mail as an
open saved view would. The other tabs keep the facets, Tags and Inboxes. The
mobile filter drawer shows the same sections, with the builder's People
field. Check on Signal: Filters shows Not done selected with no badge;
choosing Done → All widens the list, shows **Save view** and **Revert**, and
Revert or Clear restores it.

### Read state and trash

In the Email view, Read status filters discovery on the server **before pagination**,
for both the mailbox list and service-backed search. With Unread selected, opening
or marking an admitted row read keeps its position across refreshes. Separate
lookups, bounded to 100 already-admitted thread IDs each, omit only the read filter;
they still enforce the tab, inbox, other facets, and (for search) the search text.
A snapshot bridges a pending lookup, but a confirmed non-match removes the row,
so archive/trash cannot be resurrected by retention. Changing the search text,
filters, tab, inbox, or user resets admission. Check that unread mail is discovered
even after 100 newer read threads, then verify focus through Mark Read and refresh
in both list and search, including with more than one loaded page.

**Mark read/unread** updates the normalized email row
optimistically. Permanent server errors roll it back; retryable transport failures
can leave the action in the durable queue. Mark unread sends only the thread ID;
the server resolves that inbox's UNREAD label and returns the canonical thread
(`__typename`, `id`, `isRead`) to reconcile the cache. The row should flip immediately
even when the client labels cache is missing or stale—no label fetch precedes the
optimistic update. Queued read/unread writes retain revalidation descriptors for
the active lists the cache does not maintain (grouped lists, filters it cannot
evaluate, a Mail page the cache cannot evaluate locally), including loaded
continuation pages. Once replay commits (even after a reload), only those queries
refresh from the server; they should not refetch over the optimistic state merely
because a write was queued. Trash
and its Undo refresh mounted GraphQL lists after the server operation finishes.
A trashed thread, from a list or from the thread itself (Delete in its title
menu, or #), leaves every pane's history, whether it was open as its own item
(`/app/email/<id>`, touch) or beside Mail's list (`/app/mail/<id>`, desktop),
and on the web the browser's Back and Forward pass over it too; once Undo restores it, the
browser's Back and Forward reach it again, while the app's own Back still
doesn't. Cleanup waits for navigation and Mail's delayed cursor-follow before
pruning the thread's older entries. The follow wait ends after one second if
the list cannot move (for example, after trashing its last row), or on Undo or
a session change. A thread still shown then is excluded from that cleanup so
the pane stays in Mail; closing the pane or navigating away ends the wait too.
Press # right after opening a thread, while its mark read is still on its way:
the row must leave the list and stay out once the mark read lands.
Archive-based
Mark Done, Mark Not Done, and Undo/Redo use `setEmailThreadArchived`: `inboxVisible`
updates optimistically in the normalized cache, and each reversal is a distinct
ordered queue entry. The server resolves the thread's owning/delegated inbox;
no client INBOX-label lookup is needed. Confirmed writes revalidate the mounted
lists the cache does not maintain, including continuation pages; queued writes
retain those descriptors for replay without refetching over optimism. Callers preserve the queued disposition and
skip REST/TanStack email invalidations as well, including Done/Undo batches and
thread archive replay. Committed writes and failed non-queued batches still
reconcile. Permanent failures roll back the failed intent.
Mark Done and Mark Not Done on a selection, even of one row, send one
`setEmailThreadsArchived` per 100 threads.
The server sends Gmail one label write per inbox, for only the messages whose
labels change, and lists the threads it could not change; those settle as
rejected, with their unchanged state reloaded, while their siblings stay done.
A database or queue outage that changes nothing fails the whole request.
Check Signal/Noise removal and All's done indicator, then Undo/Redo, including an
offline action followed by reconnect. Also wait for provider/metadata synchronization
before Undo, and repeat after reloading: an archived received thread can lose its
inbox-sorting timestamp but must still be unarchivable. Sent-only threads and
unsent drafts cannot be unarchived; sent mail addressed back to its sender can.
Mail sent to yourself is received mail: it arrives in the inbox and stays there
when read, unless it is in Trash or Spam, and Not spam or Restore brings it back
to the inbox, as for mail from someone else.
Threads without received mail hide Mark Not Done in the header, row, menu, and
hotkeys. Older sent-only threads still offer it until their
metadata is next recomputed, and the server rejects it.
Bulk Mark Not Done settles per email: a rejected
sent-only/draft thread stays done, while successful and durably queued siblings
remain restored. Only accepted
threads get their notifications restored. Notification or list-refresh failures
warn without rolling back accepted unarchives. Verify mixed committed/queued/
rejected selections, partial-success counts, and that a queued sibling prevents
shared-list refetch even when notification restoration fails. With the normalized
cache, a list the cache maintains is not read again after Done, Not Done, Undo,
read/unread, an entity notification update or a draft save: the optimistic write
and the returned records update it, and it re-evaluates from the cache (FE-58).
Every Mail tab is maintained once its local evaluation succeeds; grouped lists and
filters the cache cannot evaluate are still read again. A reminder reads its
thread again. Home's work-feed Done and Undo return no notification rows, so they
still read every notification reader again. In the
network panel one `e` in the Email view sends its two mutations and no `Soup` or
`SoupNotifications` query. Verify the open-thread header too:
Mark Not Done remains available for an archived received thread whose inbox timestamp is
missing; the server decides whether its received-message history allows restoration.
For optimistic mutation interface changes, delay the network response and verify
that only the affected row's read/done indicator changes, with scroll position and
unrelated rows retained. Quickly reverse the action, then reject the first request:
the later intent must remain visible. A stale refresh while either write is pending
must not clear its optimistic state. A retryable failure should remain queued;
a permanent failure should restore only the failed intent's fields.
With two views of the same thread mounted, a read/unread or archive scalar
change should update both existing query stores without a full query reread.
Observers of unrelated fields should stay idle. Changes to links, record
identity, or unsupported query projections still take the cache reread path;
a subsequent scalar update must not cancel that pending structural refresh.

The service retains both replica-backed Soup reads and a primary-backed email
writer. Email mutations and their uncached reply reloads use the primary; ordinary
GraphQL/REST lists, direct Soup lookups, and realtime Soup hydration use the replica.
A mutation reply is fresh, but subsequent list refetches are eventually consistent
and can still return replica-stale read/archive state. Test that boundary separately
from mutation reply correctness. GraphQL application errors, including a failed
post-commit reply load, release the queued mutation rather than retrying forever.
Transport failures retain the existing retry policy. Draft recovery preserves local
content and offers explicit Retry using the original handle. Deploy
the backend schema containing `setEmailThreadArchived` and
`setEmailThreadsArchived` before this client.
Browser WASM and native cache builds must include the regenerated schema metadata;
native offline archive support therefore requires a full app build, not just OTA.

### Spam and Trash

The desktop sidebar and mobile tabs include **Spam** and **Trash**. Spam reads
Gmail Spam or Outlook Junk; Trash reads Gmail Trash or Outlook Deleted Items.
Account, alias, and facet filters stay within the selected folder. Mixed threads
show their latest message in that folder, and folder membership is checked before
pagination. These views read GraphQL server pages that the cache does not
maintain: a page already read can show offline, but full-text search, offline
membership and pages not yet read are not available for them. Rows share read state with the thread, so a
read/unread change shows in the open folder without a reload, but keep their
folder message and date: opening a mixed thread does not change its folder row.

Opening a row loads the thread by id. A thread whose every message is in Spam or
Trash renders as its folder row does, while All Mail lists and previews still leave
it out, so it opens whether it is read or unread. Mark read and unread, Not spam,
Restore, Report spam and Delete then return the thread's new state instead of a
"not found" error that rolls the action back. Check an unread and a read row in each
folder: the thread opens, the row turns read and stays in its folder, and it never
appears in All Mail.

Spam and Trash order threads by their latest message in that folder. Reading a thread or receiving a newer message outside the folder does not change that folder cursor. Pending provider moves affect folder membership immediately.

Use **Not spam** on a Spam row or **Restore** on a Trash row. The same
action appears in the selection toolbar for bulk restores, including on mobile.
Outlook restores received mail to Inbox and provider drafts to Drafts. Gmail Restore
removes the Trash label and preserves the remaining labels; it does not add Inbox.
Gmail Not spam moves the thread from Spam to the inbox, as Gmail's own button does:
it adds Inbox when received mail in the thread is in Spam (the user's own sent
mail, even addressed to themselves, only leaves Spam), then removes Spam. Report
spam on Gmail files the thread under Spam, then takes it out of the inbox. The
assistant adding or removing the SPAM label does the same.
Gmail restores update the canonical preview and ordering immediately, before the
queued provider write completes.
Trash, Undo and folder restores use the same bounded GraphQL mailbox mutation.
Undo of a Trash the cache has not sent yet cancels it, so it never reaches the
provider. An Undo whose tab closes before its restore is sent restores the
threads the next time the app starts for that account, unless the Trash itself
was never sent. An Undo made while the cache is paused restores them once it
is back. Undo also puts the threads back in the cached search results the
Trash's deletion dropped them from, such as Mail's search, at Undo and again
once the restore it sends is answered (an Undo left to the replay gets only the
first); a refused restore reads those searches again, and a Trash that fails
puts its threads back in them.
Each thread has its own write acknowledgement and Mail row. A committed write
whose row cannot be loaded keeps its acknowledgement and reads the thread by ID
within a fixed time budget. The durable queue can settle and retry that read
afterward. If the retry misses too, the cache revalidates mounted queries. Each
offline replayed trash write settles independently by thread. A selection of
more than 32 threads goes as one mutation per 32, each queued as soon as the one
before is in the queue: Trash 70 threads, close the tab right away and reopen,
and every one must end in Trash. Without the cache (paused or unavailable), each
batch still waits for the answer to the one before, so a tab closed meanwhile
leaves the rest unmoved.
A rejected thread keeps its state and other acknowledged threads stay in Trash.
Returned and recovered rows update Inbox and other locally maintained Mail lists.
Spam and Trash still get membership and their list-specific preview from the
server. The mutation queues those reads once per batch, including after offline
replay. An offline trash removes the thread from locally maintained Mail as
soon as the write is queued. A restore uses the server's returned previews
to place the thread back in the right Mail views.
Outlook uses pending mailbox operations, and the thread's operation notice shows
provider confirmation or failure. Gmail uses the existing queued label-sync path
and does not expose those operation notices. A success toast means the request was
accepted, not that the provider has confirmed it. Read/unread actions, provider
sync events, inbox backfill and inbox removal read the open folder list again. Outlook operation polling runs
while the thread is open; otherwise
folder refresh follows the provider sync event. The unread facet remains
thread-level, so an unread reply outside Spam can make its Spam row unread.
Bulk restores send one write at a time through the durable cache queue and
bound parallel requests when the cache is unavailable. Failed requests remain retryable, and a partial
bulk failure does not undo successful restores. While a restore is pending, switch
folders and select another row; completing the old restore must preserve the new
selection. The same applies to selecting different rows in the original folder.
Restoring an individual row also preserves selections on other rows.
No permanent-delete action is added.

### Cached Mail filtering

The per-query caches for email threads, channels, and native offline document
context reopen closed IndexedDB connections. Verify a cached read and a subsequent
write after closing the connection, then clear/logout during recovery: old-account
entries must not return. These caches retry only transaction creation; persistent
storage failures still follow the existing cache fallback behavior.

Hold or fail `/crm/member-access` during sign-in, then save an inbox signature,
mark a thread read and unread, toggle its star, move it to a folder, and move
another thread to Trash. Open Spam and Trash and verify their message rows,
then restore a message. Open a thread's reminder menu, wait for its choices to
be enabled, schedule a reminder, and remove it again. Notices, row state, folder contents, and provider labels
must update, and cached personal thread messages must remain readable. These
inbox-authorized operations do not depend on CRM access; CRM-shared thread and
attachment reads still require CRM access.

Performance check: switch Signal → All twice against a large synchronized cache.
Dense local pages use bounded sort-index candidates rather than sorting the entire
mailbox. Sparse filters and large timestamp ties retain the exact fallback plan.
A filter result, row fragments, and final revision that agree must be accepted even
when background hydration advanced past the revision observed before the request;
that alone must not trigger another filter scan. Also verify local Load more,
same-timestamp ordering, and pending archive/read changes.

With GraphQL caching enabled (browser or native Tauri) and the email metadata backfill synchronized,
All, Signal, Noise, Drafts, Sent, Calendar, and Shared support tab changes and new
filter combinations while offline: account selection
(including delegated inboxes), read/unread, and archive-based Done/Not Done. Mail Done
means `inboxVisible = false`; it is **not** notification lifecycle state. Signal/Noise
retain their Inbox scope, so archived mail is found in Archived (All + Done).

A `Showing cached mail` notice identifies results over synchronized metadata, not a
claim of complete mailbox coverage. On an online cold tab, hold the first server
response and verify that an empty local page keeps the loading indicator visible;
show the empty state only after the query settles. Nonempty cached rows remain
immediately usable. Confirmed empty pages stay empty during background refreshes,
and offline or cache-only views do not wait for HTTP.
These lists paginate locally beyond the first
page without a server cursor. Filter or engine-generation changes restart
the local page chain, and a cache write re-reads it through the last row already loaded; online server results take over again when available. After
reconnecting, `Load more` follows the same server page chain as the displayed rows,
not a leftover local cursor. Account choices are cached in the viewer-scoped GraphQL catalog. Timestamp ordering and date
headers use the selected Mail view's indexed timestamps, not a preview cached from
another view. Drafts and Sent display their latest eligible message snapshot, even
when a newer normal message is the ALL preview; no message bodies are needed.
Sent also requires a canonical outbound timestamp. Trashed messages cannot supply
these cached previews. All Mail also excludes spam/junk, including its cached preview and
non-draft baseline after draft edits. Mixed threads show the latest message outside
spam and trash; excluded messages must not consume a page slot. Drafts and Sent
keep their own canonical preview membership. Mail profiles v5/v6 require fresh
server metadata after upgrading, so older spam-inclusive cache entries cannot
reappear. HTTP and WebSocket clients explicitly negotiate the Mail capsule profile.
Absent/unknown capabilities receive legacy v2 capsules, preserving old native draft
queue admission. Browsers advertise v5; native clients do so only after verifying
installed iOS build 193 or Android build 20 (unknown/desktop builds retain v2).
Native discovery falls back to v2 after 1.5 seconds and retains that result for
the session, so unavailable IPC cannot indefinitely delay GraphQL requests.
The HTTP transport and WebSocket connection-parameter spans record the selected
profile and whether discovery used the browser, a supported/unsupported native
build, failed, or timed out; they do not include native error text.
Current engines treat v2 capsules as incomplete and use the network for Mail lists.
Deploy the backend (including its CORS capability header) before the new frontend.
The backend can deploy before store releases; native v5 offline behavior still
requires the corresponding native cache update.
Verify Gmail labels and Outlook
folder state. Calendar uses the authoritative thread calendar-attachment flag.

A successful authoritative `Soup` first page also invalidates cached Mail facts
that match its supported view/filter but are missing inside its covered sort
range (including timestamp/ID ties). An exhausted page covers the remaining
matching range, including an empty result. This checks at most 500 local matches
per write; larger stale sets converge over refreshes. It preserves normalized
threads, and keeps a row with queued writes unless its stored facts and each
prefix of those writes all still match the page (a queued mark read does not
keep a thread the page left out; a queued Undo of an archive keeps its row). It
does not use cursor pages or backfill gaps as negative evidence. An older open
view's server snapshot cannot restore
explicitly invalidated membership; pending local edits still take precedence,
so an older view can list a thread its first page dropped (the trashed thread
with a queued mark read) until that write settles.
Invalidated facts stay unqueryable until a full canonical snapshot arrives,
rather than guessing whether a thread was moved or
deleted. Verification: seed stale Noise matches between returned rows, apply a
first page, switch Drafts → Noise repeatedly, then reload without reseeding;
stale rows must stay absent while rows beyond the page remain. This runs against
real browser worker/WASM/OPFS storage in `mail-reconciliation.browser.e2e.ts`.
The stronger `tests/functional/optimistic-mutations.spec.ts`
mounts the production Soup source and normalized exchange with a small Solid row
renderer. It holds local evaluation until the saved server list renders, then
holds HTTP until local evaluation finishes. Every observed DOM row-ID state must
stay identical through network settlement, repeated Drafts → Inbox → Noise visits,
and an OPFS reload. The unrepaired first visit must expose and remove the seeded
stale rows as a positive control. Each run saves `rendered-row-transitions.json`;
removing the adapter's `first_page_updates` call and rebuilding WASM must make
this test fail on the transient extra rows, not on final membership or a timeout.
Native persistence reconciliation requires a rebuilt native cache adapter.

Shared requires a last-known thread grant through the viewer, a team, or an active
channel, plus the existing Mail UI rule excluding viewer-owned threads. Merely
having a different owner or a delegated inbox does not qualify. Shared metadata has
its own full-scan backfill before body hydration. A successful complete scan marks
old entries it did not return incomplete (not deleted); a failed or cancelled scan
preserves last-known evidence. If concurrent cache changes invalidate the prior
membership snapshot, hydration continues but that scan cannot revoke old evidence.
Interrupted Shared scans restart at the beginning so
scope reconciliation never mistakes a suffix for a full scan. Offline access is
necessarily evaluated from the last synchronized grants.

The lightweight metadata backfill runs before body hydration. Its refreshes scan all
metadata: message-time watermarks alone miss archive/read changes on old threads.
Filter availability therefore does not guarantee that opening every message body works offline. Missing
projection proof is unknown, never false. A retained invitation keeps its fetched
preview while read/archive flags update immediately, including rollback and undo.
Check the retained invitation itself: mark it read, archive it, reject an archive,
and undo a committed archive before metadata hydration finishes. Older cache hosts
must still refresh affected lists after commit. Scroll across a retained row and
check that the next page remains ordered; a baseline beyond 5,000 rows returns to
the live server list instead of freezing local membership.
Tag selections use cached property postings;
attachment filters use the `mail-attachment` facts projected from each thread's
attachment types, by the MIME prefixes of the server's thread flags. Sender/recipient filters and
non-created/updated sorts remain outside this local profile. Grouping and sort-selector
coverage are separate from the filter-selection matrix. No cache-format wipe is required: Mail uses a separate versioned profile
and a new backfill checkpoint, preserving existing queued work. Deploy the backend
schema additions before the client: it selects canonical message eligibility/recency
fields, body-free canonical preview references, and viewer-relative share facts.
The property-aware profile (`soup-mail-v6` now) and new backfill checkpoint rebuild Mail proof without
changing the persisted mutation queue format. Native Tauri maintains the same
predicate projections and local page contract as the browser.
Checkpoint v14 restarts older scans to populate property-aware indexes without wiping
queued work. A background network failure does not hide a usable current-query
cached Mail page; server-reported GraphQL errors still surface.

Native filter evaluation requires a full native app update, not just an OTA
frontend update. Older binaries retain their previous unsupported-filter fallback
while Shared Mail network backfill continues. The temporary compatibility guard
can be removed once a full native release includes the filter command and OTA
delivery excludes older binaries.

For Linux desktop automation, see the [native E2E guide](../../apps/web/tests/native/README.md).
The first scenario covers Signal → Noise → All after disconnecting both native
HTTP and WebSockets. iOS shares the native cache code but is not yet covered by
that driver.

**Reading pane.** On desktop the header's columns button (or `Shift+V`) shows
threads beside the list instead of in its place; the choice is remembered per
browser. A pane too narrow for the header's actions hides the columns button
and the Focus sort before Search would leave the pane, then shows the inbox
tabs as icons alone (a third of a small window); `Shift+V` still works
there. The list keeps its own keys: j/k and arrows move the cursor and the
pane follows it (replacing history rather than adding entries) while the list
keeps focus, even if the thread is still loading; Mark done on
the open row follows the next row (an action on another row, such as the one
under the pointer, leaves the pane alone), and the open row keeps an accent
marker while the pointer highlights others. Rows there are full-bleed bands, not
rounded insets, and the open row's accent bar runs the row's full height. Enter
or a click opens the row and moves the keyboard into the reader, as does any
click inside the reader. Its keys live in a child hotkey scope so they never
replace the list's, and while it has the keyboard the list's keys stand down,
so `x`, `Cmd+A`, `End` or `Shift+Enter` in the reader never act on the list.
j/k in the reader step threads and move the list cursor with them, replacing
history. Escape in the reader, once there is nothing to unwind, hands the
keyboard back to the list without closing the thread. Narrow email rows here
stack senders and date, subject, and one preview line beside a slim unread-dot
gutter (no per-type icon); unread rows are bold, hovering swaps the date for the
row actions, and hovering the gutter shows the select checkbox. Phones keep
their own touch email rows, with the sender's picture on the left. Every email
row titles the thread as its header does: repeated leading `Re:` prefixes are
dropped, and a blank subject reads `[No subject]`.
Without room for both (narrow split, collapsed window) the pane folds away and
a thread replaces the list as usual; the thread remounts, but a reply draft
survives. The divider can be dragged; the list keeps that width, remembered per
browser, across reloads, window and split resizes, and sidebar changes, while
the reader takes the rest. In a window too tight for both, the list gives way
before the sidebar does and returns when there is room. Verify that
list `e` still works after switching threads in the pane (the reader's `e` must
not replace it), and that after j/k the grid still has focus: the next Enter
moves into the reader without opening a reply. While the thread has the
keyboard, `e` with the pointer on another row that is the highlighted cursor
marks that row done, as its hover Done button does: the open thread stays, and
the list takes the keyboard. A row that cannot
be marked done takes the `e` and nothing happens. The open thread's own row, a
row the cursor has left (j/k in the thread, or a scroll that moved another row
under a still pointer), and `g e` / `c e` keep their old meaning.

In the new Email view, ordinary row activation opens the thread inside
`/app/component/mail`. On desktop the thread's header has a Back arrow instead
of breadcrumbs; it returns to the filtered list (hidden in the reading pane,
where the list is already beside the thread). The subject, tags and
participants stay put while only the messages scroll. A subject of more than three
lines is cut with an ellipsis, on desktop and phones, and the **Show full subject**
button in the title's bottom corner shows the rest (on desktop a very long one
scrolls in place) until **Show less** or another thread. The subject shown, including
its last word beside the title action, supports text selection. Pressing `Escape`
in the open thread with focus outside any input returns to the originating list
once there is nothing left to unwind (an open reply, an expanded body, or a
focused message each take one `Escape` first). In the reading pane, it restores
list focus without closing the thread. The list keeps the row you came from
focused and comes back at the same
scroll position, scrolling only if j/k in the thread moved focus off screen. If
the focused row leaves the list without a list `e` (a reply in Signal marks it
done, or another device archives it), focus moves to the row that took its
place, not the first row. The `⋯` email title menu
right after the subject's last word (beside **Show full subject** when the subject
is cut), in place of Copy subject, holds **Ask AI**,
**Create a Task**, and the other thread actions. On desktop, **Mark as unread**, **Mark done**,
and reminders share one outlined group at the right of that header. Separate
groups contain **Previous item** / **Next item**, icon-only **Ask Macro** / **Create
task**, and the **Share** icon and label / copy-link icon. On touch (phones and
tablets) the thread header has only Back, the subject, and the Info button:
tapping the subject opens the title menu as a sheet, which holds every thread
action including **Ask Macro**, **Create task**, and **Remind me**, and Info
opens the details sheet. On a phone, Delete from the title menu of a thread
opened from a list returns to that list; Mark unread returns only to Search
(`mobileListExits`). A thread open in Mail on touch has the
same header. Beside the list on wide touch it has no Back. The arrows
follow the current filtered list and disable at its ends. When the open thread
leaves the list while it stays open (a reply in Signal marks it done, or another
device archives it), they step from its former neighbours. Mark done advances in
that list. In a list, the Mark done, Mark as not done and Delete keys act once per
press: a held key auto-repeats, and those repeats are ignored. Mark as unread (in
the header or title menu) returns to the originating list with its tab, inbox, and
filters preserved. Pressing `u` with focus in the desktop reading pane keeps
the thread open. Its envelope then offers **Mark as read**, including after
the unread write reaches the mailbox. Mark as not done and Mark as read stay
on the current thread.

Opening a thread marks it read unless **Settings → Email → Behavior → Mark
as read when opened** is off (a per-device preference that open tabs follow
at once; a thread already open keeps the choice it opened with). With it off,
neither the list row, the Notifications row nor the opened thread marks it
read, and an unread thread's envelope offers **Mark as read** from the start.
The envelope then follows the thread's read state, so a new message, or a
read the mailbox refuses, offers **Mark as read** again. Opening still clears
the thread's notifications, but the thread keeps its unread dot, the Mail
badge and its Notifications row unread until it is marked read.

On desktop, Mail returns to the list immediately and shows the unread
write's success or failure once the mailbox answers. An unread write
queued behind the opening read also reports its eventual result.

Opening a saved draft from **Drafts** shows the title menu beside Back, since
the composer has no subject line above it, and keeps the applicable header
controls. Verify these remain
available when returning to Drafts and reopening the draft.
On desktop a new email opens inside the Email view at `/app/mail/new`, from
Email's **New**, the app's New menu, a `mailto:` link, a calendar event's
guest email, or the agent's send-email card: the composer takes the list's
place beside the Email sidebar, and the reading pane folds away while it is
open. Its Back arrow returns to the list. Replies stay in their thread. On
touch away from phone width it opens at the same URL in the preview pane
beside the list, with the phone composer's header actions; narrow panes add
Back. Phones keep the full-screen composer. Check with the reading pane on and off that
the sidebar stays usable while composing, that Back and sidebar tabs return
to the list without the draft in its URL, that reloading keeps the draft, and
that a second **New** starts an empty composer.
**Delete** in the title menu moves the thread to Trash and returns to the same
filtered list. Its toast offers **Undo** to restore the email.
**Sender → Signal**, **Sender → Noise** and **Block Sender**, and the sender
commands in the command menu, appear only when the thread has a sender other
than you. A thread you sent alone omits them.
In Noise, choose **Sender → Signal** for a thread in the list. The thread
leaves Noise, and switching to Signal shows it without reloading Mail.
With an email row focused or selected, open Command-K and search **Block Sender**
to block its sender. The success toast offers **Undo**. Multiple selected email
rows apply the action to each sender in its linked inbox; mixed selections and
emails without a sender omit the command. This command has no keybinding.
**Download .eml** in the title menu saves the thread's newest sent or received
message (drafts and sends still in flight are skipped) exactly as Gmail or
Outlook holds it, named after its subject. Anyone who can view the thread can
download it; verify the file opens in a mail client and that a thread holding
only a draft does not offer the action.
Verify that opening the title menu, returning to the list, and reopening a thread
preserve working menu actions and header controls. Repeatedly navigate forward
and backward, including after returning to the list: the subject and email body
should remain visible without reloading.
Shift-click opens a standalone split at `/app/email/<thread-id>`, which remains
the destination for direct links and legacy surfaces. **Copy Link** on a
thread copies `/app/mail/<thread-id>` from a row, the title menu, the Share
dialog, or a reminder notification. The link opens the thread in Mail and
pastes as an email mention, which shows the subject on one line. Click a message header to
expand or collapse it; `Show N hidden messages` reveals the collapsed middle of
a longer conversation. The arrows and `n`/`p` stop on that row, which then
shows the selected wash, and Enter there opens the hidden messages. A
standalone link with
`?email_message_id=<message-id>` loads older pages as needed, expands the target,
scrolls it into view, and briefly highlights it. For navigation regressions,
exercise both a recent message and one outside the first page. Open another
target while loading or highlighting: the previous request must not scroll the
new thread or clear its highlight. Closing the split cancels pending positioning.
### Sharing a thread

The thread's **Share** dialog forwards it to people or channels at **Can edit**
by default. Its access dropdown also offers **Can view**. The owner can see,
change, and remove grants to channels they participate in, including a direct
message created when they share with a person. Edit lets a recipient reply:
they get Reply, Reply all, and the inline reply box, sending from an inbox of
their own (their primary unless they pick another in From), never the owner's.
Forward stays with the owner, since it re-sends attachments held in the
owner's inbox. The reply starts a thread in their inbox and threads under the original
for every other participant through `In-Reply-To`/`References`; the owner's
thread is untouched. View recipients read without a reply box, and only the
owner keeps tags and side-panel edits. To verify, share a thread from one
account at each level, open it from a second account under Shared, reply at
edit, and check the reply arrives in the first account's conversation.

The load gate and message body share one live thread source in both hosts. Cached
body rendering should not wait for a second thread fetch, optional References,
or inbox metadata. Inbox-dependent actions stay gated while ownership is unknown;
explicit inbox IDs must never silently route to primary while links are loading.
Background refreshes and older-message loading still update the same thread.
Verify with API traffic delayed and with previously opened bodies offline.
Collapsed thread cards use a compact text snippet; expanding mounts the message
body and its attachments. On phones, messages form flat rows with horizontal
separators and 16px side gutters; collapsed previews show one line. Desktop
keeps rounded cards matching the chat composer: soft shadows in light mode,
the same subtle 3D rim in dark mode, and a faint hover tint. The selected
card uses a 2% ink wash, brighter than that hover and lighter than a hovered
settings row. Desktop selection does not add an accent-colored ring; keyboard
focus has a neutral outline.
On touch, the floating Reply, Reply all, Forward, previous/next email, and done
controls sit on the mobile dock's own surface (`MobileDockIsland`) in both
themes. An unavailable previous/next control dims its arrow while its island
stays opaque. When the row is too narrow for every label, Reply, then Forward,
then Reply all drop to icon-only pills until it fits on one line; check at 320,
375, 390 and 430px.
Reply all, in the message header and on touch, shows only when it reaches
someone Reply doesn't: a To or Cc recipient other than the sender and the
inbox the reply sends from (with its aliases). A reply to a message that inbox
sent already goes to everyone it went to, so it has no Reply all; one the
inbox sent only to itself goes back to it, as in other mail apps, rather than
opening with no recipients. A message from another
of the viewer's inboxes counts as someone else's, as it does in the composer.
Send on a reply whose recipients were all removed sends nothing and shows
"Please select at least one recipient" under To, opening the desktop reply's
recipients, as the new-email composer does, until someone is added.
Replies appear inline on desktop and in a full-screen composer on touch devices,
including tablets. Reply, Reply all, and Forward use the same grouped header
actions as new email: attach, schedule, and send. The schedule clock matches
Attach's touch icon size. The Back control returns to the thread, saving a
reply with content as its draft without asking (the new-email composer still
offers Save Draft or Delete Draft); the reply's trash deletes it. Escape,
Android Back, a swipe down and navigating away follow the same close flow,
including Escape with a header button focused. Closing an empty reply discards
its local/server draft, so no empty Draft card is left in the thread. Saving
must finish before leaving; a failed local save keeps the composer open. The message list
stays mounted underneath so closing a reply preserves its scroll position.
On touch, a saved reply shows as a card at the end of the message it answers
(which stays expanded), where desktop has its inline composer: a **Draft** row
with its opening words on one line, and, for a draft Macro wrote, the
**Drafted by Macro** footer with Rewrite. Tapping the row opens the draft in the
composer; the trash at its right deletes the draft without opening it, the way
the composer's trash does (no confirmation, no undo; a scheduled draft asks for
its schedule to be cancelled first). A draft deleted in another tab, from
its composer, its card or the Drafts list, leaves the card at once, and Reply
there starts a new reply, whose card then shows in both tabs. A reply already
open there closes with "This draft is no longer available"; text typed into it
meanwhile is kept as a new draft without a "could not be saved" warning, and
one Back closes it. Opening a
thread never opens a draft by itself, on phones or tablets; after Back the card
shows the saved text.
For a thread shared at Edit, write a reply from the reader’s inbox, wait
for it to appear in that inbox’s Drafts, then reload the shared thread.
The reply composer reopens with the saved text.
On desktop, a saved reply that reappears with its thread (opening it, stepping
to it with j/k, the reading pane following the list) stays unfocused, so the
next j moves on instead of typing into it; `r` or a click continues it.
Escape in a desktop reply hands the keyboard back to the message it answers
(the selected message, else that one): a reply with text stays open with its
draft, an empty one closes and discards its draft, and a menu open in the
reply (emoji search, mentions) takes the first Escape.

**Draft reply** (`enable-email-draft-reply`: on for everyone on a local stack;
deployed dev and prod read the PostHog flag, so dev needs its dev condition)
asks Macro to write a
reply draft to the latest message of a thread in one of the viewer's own
inboxes (where Forward shows). Desktop: the ghost button at the right of the
collapsed **Reply…** bar, and the title menu after Ask Macro. Touch: the same
button where the draft's card would be, at the end of the last message, and the
title menu; the floating reply row has none. Pressing it opens an inline,
auto-growing instruction field. Enter submits (including an empty instruction),
Shift+Enter adds a line, and Escape cancels and returns focus to the button.
While it writes, the row reads **Writing a reply…** with a spinner and the
instruction in muted quotes; the draft then shows through the ordinary
draft handling (inline on desktop, the draft's card on touch) with the
**Drafted by Macro** footer and Rewrite. Rewrite opens the same instruction row
under the composer, uses its current text including unsaved edits, and locks
editing and sending until the whole replacement arrives. It saves through the
same composer, retaining recipients and attachments. On touch, Rewrite from
the draft preview opens that draft's composer with its instruction row. Errors
keep the original text and instruction for Try again. No chat or split opens.
The Draft reply button is hidden while the latest message
has any reply draft or a reply is open, and disabled offline. A draft saved
meanwhile wins: the toast **This thread already has a draft** and that draft
shows. Failures
show **Failed to draft a reply** with Try again; an AI usage limit (a chosen
paid model) also shows the usage-limit dialog. With **Draft replies to
Focus emails ahead of time** on (see [Settings](settings.md#email-draft-reply)),
Focus threads that need a reply get a draft written in the background, shown
like any other saved reply.
Desktop draft bodies and app-controlled message text use 15px, matching channels.
HTML messages with preserved sender typography retain their explicit sizes.
Desktop reply actions sit together at the bottom right: discard, attach, schedule,
then Send, with circular hover backgrounds inside the card's 16px padding.
Standalone compose uses one right-aligned row inside its 16px content padding:
delete, attach, insert image, format, schedule, and send. Touch compose uses its
header toolbar, which has no insert image button. **Insert image** opens an
image-only picker and inlines the chosen images at the cursor, uploading and
sized like pasted ones; a video chosen there is ignored.
`R` replies to the sender of the selected message, or of the latest message
when none is selected. `Enter` (after expanding a collapsed selected message)
and the desktop **Reply...** box open reply-all;
there is no separate reply-all shortcut. `F` opens a forward and focuses To.
A new email also focuses To once it mounts, unless the user already moved to
another field: with the CPU throttled, click Subject right after opening compose
and type; every character must stay in Subject.
In new emails, replies, reply-alls, and forwards, `Cmd+Shift+C` (`Ctrl+Shift+C`)
reveals and focuses Cc and `Cmd+Shift+B` does the same for Bcc, expanding a
collapsed reply header; inside a composer they never fall through to the
thread's Copy link. Clicking the Cc or Bcc button also focuses the revealed
field, so typing goes there instead of to app shortcuts. On a phone, tapping
`Cc/Bcc, From:` in a new email or the `Cc/Bcc` arrow beside a reply's To puts
the cursor in Cc with the keyboard up. A row holding people stays shown, so in a
reply-all with Cc filled the arrow points right, shows Bcc and puts the cursor
there; it points down only once both rows show, and is disabled while the reply
can't be edited. Tab runs To, Cc and
Bcc when shown, Subject (new emails only), then the body, and Shift+Tab goes
back; the new email's Cc and Bcc buttons are left out of it. In the body,
Shift+Tab outdents while there is something to outdent and otherwise leaves.
While an editable field is focused, Escape is handled by that field before the
close-reply shortcut.
An edited reply remains a draft when navigating away and returning. Standalone
compose also flushes pending edits when leaving through app navigation. Switch
views immediately after typing, before the 500 ms autosave debounce: the old
thread must close, further navigation must work, and reopening must retain the
last edit. Repeat with an existing draft and a new reply. When leaving a
mobile composer saves (the reply's Back, or the new email's Save Draft), a
failed local flush is reported and keeps the editor open with its contents
intact. After another edit saves successfully, leaving works again. Reopen an existing reply after
clearing its body: the saved empty body must not restore the original quoted HTML.
During send or discard, its sender and scheduling controls cannot change the operation.
Attachments that can be opened are buttons named by their filename; Tab to one
and press Enter or Space. Removal is a separate button named `Remove <filename>`.
Removing a forwarded file keeps the received original.
Files that would push the email over the sending inbox's delivery limit (18 MB
on Gmail, 25 MB on Outlook) are not attached:
a confirmation (a drawer on phones) offers to upload them to Macro and share
view-only links instead. Confirming inserts one link per file at the end of the
written message, above a reply's quoted thread, and the draft autosaves; Cancel
adds nothing. Files that fit still attach, and the same check covers files
dropped onto the body.
With an Outlook From, a subject over Exchange's 255-character limit stays as
typed, the field is marked invalid, and a hint under it gives the length. Switching
From to Outlook flags an existing long subject; Gmail senders show no hint. The
hint does not block saving or Send.
To forward from another inbox, open Forward, expand the forwarding envelope on
desktop, and select a different account in From (already visible on mobile).
Forwarded files must remain attached after switching to an owned or delegated
inbox, saving, and reopening the draft. Send must fetch the original files from
the receiving inbox while using the selected From inbox for delivery. A scheduled
cross-inbox forward must not download a source whose inbox access was revoked
after saving.
Switch one message's composer between Reply and Forward on Gmail and Outlook.
A reply sends without the forwarded message, including after a forward from that
composer failed to send. A reply showing its quoted text sends the forwarded
message once switched to Forward. A saved forward reopened from its thread, its
local copy, or Undo still reads **Forwarding** with a `Forward — @mention…`
placeholder: Forward keeps its recipients, and Reply turns it into a reply
without the forwarded message. A saved forward opens with the forwarded message
folded (Undo restores the fold as it was). When it takes the keyboard (always
on a phone; after `f`, Forward or Retry on desktop) the cursor goes to the end
of its note, not its filled To. A reply quoting a message that was itself
forwarded stays a reply. Collapsed content is named: **Show forwarded message**
on a forward, **Show quoted text** on a reply. The toggle beside the editor keeps
the name `forwarded message` or `quoted text` and reports whether it is pressed.
With **Add to replies & forwards** on, the **Signature** bar sits between the
written message and these controls on desktop and mobile, where sending inserts
the signature above the quoted thread on Gmail and Outlook. On a phone the
controls follow the note and its signature, above a drafted reply's bar, not at
the bottom of the screen.
Check recipient suggestions from a Gmail and an Outlook inbox. Typing a full
address and pressing Enter commits that address, ahead of longer matches such
as `person+tag@example.com`, whether or not it is a saved contact. That holds
when contacts or their names load after typing starts and reorder the list,
including under a resting pointer, and when the address was typed or pasted
before suggestions loaded. Name-word prefixes and single-term address local-part
matches (exact or prefix without `@`) outrank substring and domain-only matches;
`jo sm` and `sm jo` both find John Smith, while a domain (`gmail.com`) still finds
the contact below name matches. Across strong matches, people the viewer works with
(ordered by blended sent-mail and DM frecency, with quiet teammates floored above
strangers) lead passive contacts and strangers (who tie-break exact local part,
exact name, then prefix), and empty input stays recent-first rather than domain/brevity-weighted.
While the contact read for newly typed text is pending, the contacts already
listed who still match it stay listed and no other contact shows before it
lands (thread participants and a typed address can); none stay unless every
listed contact was read in the contact cache's current generation. Enter on a
pasted address adds the recipient the picker lists with that address as their
chip, and the address alone when it lists none.
A chip shows the name followed by the address in muted ink.
A quick click or tap in the message body moves the caret where it lands; check
it by tapping mid-word and on another line of a two-line body, then typing.
On a phone, focus the message body to fold populated recipient rows. Tap a
folded To, Cc, or Bcc summary and check that its address input has focus.
Main new-email and reply/forward To/Cc/Bcc pickers now query bounded personal
local windows rather than retaining the address book or searching the server.
Open a composer immediately after sign-in with CRM verification delayed or
unavailable: personal recipient suggestions must still load. Switching accounts
while they load must not show the previous account's suggestions.
Partial synchronization remains visibly incomplete. Each field owns its query;
scrolling to the end of the suggestions (or PageDown) lists the next page below. Scoped thread addresses remain
available, but the same address must not appear twice when the directory also
finds it. Paging, closing, changing sender and searching must preserve selected
custom/off-page chips. After selecting a custom address, search for a different
person and wait for asynchronous results: Enter selects the matching person, never
toggles the unrelated custom chip. On touch, Next keeps input focus. Automated mailboxes are
excluded before native limiting, except for complete explicitly typed addresses.
Press Send with To empty, then add a recipient: the error clears at once, as a
missing message or subject error does once filled in. Suggestions leave out
automated addresses (`notifications@`, `mailer-daemon@`, `postmaster@`,
`bounce@` and no-reply or do-not-reply addresses); typing one in full still adds
it. Reply on a bounce goes to its sender, as for any other message.
With a typed address chip in To or Cc, type text that is not an address
(`notanemail`) and press Enter, or `bad@@x..com` and Tab: the chip stays, and
the text stays in the field to be corrected. A typed address already chosen is
not listed again in the suggestions.
When checking draft autosave, edit the body of a draft with uploaded or forwarded
attachments, wait for the save, and reopen it; the attachments should remain visible.
In a long thread, scroll away from the bottom while a draft save is pending.
After repeated saves, the scroll position, editor selection, and received-message
DOM must remain stable on desktop and mobile. Reopening must show the saved body.
Repeat with a save completing after the thread closes; reopening must still
load the latest saved draft.
Ordinary queued saves must not request another `EmailThreadPage`; a missing
thread snapshot or a move between inboxes still requires reconciliation.
AI email tool drafts persist body-only edits; changing recipients or the subject
is not required to save the body.
For an AI-drafted reply with no explicit sender, the backend selects the inbox
that received the original message. Delay the reply-inbox lookup: the composer
shows `Resolving sender...`, hides the signature, and disables Send (including
the keyboard shortcut and batch submission). Fail the lookup and check Retry; choosing a From inbox
also enables sending immediately. A late lookup must not overwrite that choice.
Implicit senders omit `from` on edits and sends. An explicit sender is preserved
even while inboxes load or after disconnection; an unavailable sender blocks Send
until another connected inbox is selected. New emails default to the primary
inbox after inboxes load; until then the desktop From row keeps its place with a
placeholder. The first compose after sign-in, including from All inboxes, opens
editable with Send available, because the device outbox is read at sign-in.
Repeat on mobile using the expanded `Cc/Bcc, From:` row.

With GraphQL draft queuing enabled, working copies and pending attachment bytes
are saved on this device independently of the mutation queue. A failed server
save must leave the draft discoverable in **Drafts** (including grouped views)
and in its reply thread. Saving is silent on desktop and mobile while online: no
saved or syncing text appears. Offline, once an edit is saved only on this
device, the composer shows **Saved on this device; waiting to sync** above the
recipients until the server acknowledges it. A failure shows a banner in the same
place with **Retry** (or **Retry discard**); a discard still on its way to the
server shows none, however long the queue takes. A discarded working copy loses
its **Saved on this device** row in Drafts at once, even while its first save is
on the wire; a refused discard brings it back with **Retry discard**, also in
the thread it was discarded from, where Reply reopens it. A discard covers only
the text its view showed: if another tab wrote past it, the draft stays and the
view says **This draft changed in another tab. Reopen it to discard the latest
version.** Text typed after the discard by another tab, or another view of the
same draft, is kept there as a new draft, which the discarding thread shows
without a reload. If a reload
interrupts a new email's discard mid-save, its server row stays until the delete
lands. A reply that fails before its first save is answered reopens as its own
copy with that banner, not as the draft the save made on the server. A server
fault on a draft save
or discard is retried twice before it counts as a failure. While the local cache
restarts it retries by itself and the composer shows nothing; if unsynced edits
are still waiting after 15 seconds, the waiting notice appears with **Retry**.
Once local storage needs recovery the banner offers **Reload** instead. Neither
appears in the toolbar or the mobile header actions. Verify the banner on mobile
sits below the header and that editing while failed continues saving locally
without repeatedly submitting the rejected request. If sender metadata is still
unavailable, the local draft is retained; reconnect and select an inbox before
editing to resume synchronization.

Unqueued first-use drafts also appear in mobile name search and the current Mail
view's Drafts search, without requiring a cached thread record. A working copy
preserves confirmed thread flags for facet filters, and a subject mismatch never
hides a matching server body or cached sender hit. Inbox, alias, and facet
selections still apply; a draft without an inbox is visible with All inboxes
selected. Sender metadata warms alongside GraphQL backfill, before opening a
composer. Test an empty sender catalog too: create a draft offline, restart, find
it in Drafts/name search, and reopen its subject and body. Reconnect, select the
sending inbox, edit, and verify it syncs without a duplicate row. Reopen an
unqueued local draft while online too: its temporary thread's server 404 must
not hide the local composer or mark that temporary ID read. Confirmed server
threads still respect deletion/access errors; local working copies do not
override authentication or permission failures.
Local draft storage reopens unexpectedly closed IndexedDB connections. If creating
a transaction fails because the connection is closing, it retries once before
running any writes. When WebKit aborts a started transaction (typically while the
iOS app is backgrounded), the whole transaction, draft or outbox, replays on a new
connection, at most three attempts; a save recognizes its own commit, so a replay
never duplicates a revision. Each edit is written locally at once; any visibility
change, such as hiding the app, also sends the debounced server save immediately
and retries a failed local write with the live editor content. Verify by closing
the draft database connection, then editing: the latest content must persist
locally and server autosave must continue without reloading. Repeat across
background/resume on an iPhone. Persistent failures still block server autosave;
copy unsaved content before restarting. Storage failures and recovery report
current page visibility and network state without draft content.
Request errors settle only after the transaction's abort event, preserving the
underlying IndexedDB error and waiting for rollback before recovery or replay. To
verify, force a request constraint failure: the prior draft must remain intact,
the error must be `ConstraintError` and is not replayed, and a subsequent valid
save must succeed.

Repeated local-save failures show one persistent warning per composer; a later
successful write or closing the composer dismisses it. Closing writes the failed
edit once more, unless send, discard, or a reset already cancelled it; if that
write also fails, a brief warning shows after the composer closes. A later
failure shows a new warning.
Retry preserves the original draft handle. An already-sent rejection drops the
local copy rather than recreating the sent message; an open composer keeps only
the text the sent message lacks, as a new draft (see below). The REST compose
path keeps its existing behavior.

Native draft recovery requires a full app update containing queue inspection and
durable mutation metadata support. An older app receiving an OTA bundle opens
the update-required dialog once and uses the existing uncached fallback. Its old queue
must remain intact, with no new claims or queued writes, until the native update.
When the cache becomes unavailable, draft saves and discards must not bypass its
preserved queue through GraphQL or REST fallback. Local editing stays durable.
A cache whose worker never started or answered, or whose database another tab
holds, starts again by itself, on reconnect, on foregrounding, and on draft Retry;
after any other failure, reload or update the app to resume server sync. Verify this
after a native upgrade-required error and a worker initialization failure; ordinary
reads still work.

For recovery verification, reject a draft save with a GraphQL error (including
legacy `retryable: true` metadata), then perform an unrelated queued action: the
failed save must release the queue. Reload and reopen the draft; verify subject,
recipients, body, and pending file contents. Retry and check that exactly one
server draft exists. If per-mutation recovery preparation fails or times out,
the queue asks again a second later, twice, and sends the mutation once
preparation succeeds: a stalled or reopening local store must not fail a save
or a discard. Preparation that fails a third time fails the mutation and
releases the queue, including legacy drafts that
have not been copied into recovery storage. Existing local working copies remain;
an unmigrated legacy edit can be lost if the queue held its only durable copy.
Verify that an unrelated queued action still completes in both cases. With
browser OTel enabled, a retried preparation appears once per draft as
`graphql.mutation_queue.retry_scheduled` with `mutation_queue.failure: local`,
and the final failure as
`graphql.mutation_queue.recovery_failed` (or `graphql.mutation_queue.skipped` with a
`mutation_queue.skip_reason`), never as a line per poll. A working copy that
then needs **Retry** logs `email_draft.sync_failed` with its status and cause.
Repeat with two tabs, a save response arriving after a newer
edit, an attachment upload completing during another local save, and Discard
while an attachment snapshot is still being saved. A snapshot based on an older
local revision must fail without replacing newer content or files, including
when another tab saves first. Reopen the draft to use the latest version.
Then open one reply in two tabs, type in the first, reload the second so it
holds that text, and send from the second. The first tab's composer must clear
without "Your newer text was kept as a new draft", even when its own last save
failed, Drafts must not gain a copy of the sent reply, and the thread must not
reopen it as a draft. Text the first tab types after the send is still kept as
a new draft, as is unsaved text when another device sends; each such move logs
`email_draft.kept_as_new` with its reason and `email_draft.unsaved_edits`. Open
a saved draft in two tabs before either edits: the second tab's first edit must
fail with "This draft changed while saving" instead of replacing the first
tab's text.

In separate browser contexts, hold a reply's save with newer text, then discard
its old draft elsewhere. Release the save before the composer reads the
deletion. The composer must explain that it kept the newer text, and the thread
must have one replacement draft after reopening. If the saved file was only
available on the deleted draft, its chip disappears and the composer asks for
the file again. If the original composer still has the bytes, the replacement
uploads them again. Repeat with a draft present in the thread snapshot but
missing from the separate draft lookup: the reply still opens from the snapshot,
and a replacement save must show the same notices and reconcile its files.
An explicitly queued draft's first server save must not show a replacement notice.

A completed discard must not resurrect on reload. Nor may one cut short:
discard while a slow save is still on its way, close the tab at once and
reopen; Reply or Forward on that message opens empty, and the next tab
finishes the delete. The same goes for Discard draft on a
row whose draft was written on this device, closed while the thread loads, and
for a discard in a tab whose cache does not answer, closed 15 s later.
A clean, fully synchronized local copy must not hide newer server edits or sent state.
While online, create a disposable reply, wait for its server identity, discard
it, then leave and reopen the thread and reload. Its local body and attachment
bytes must be gone and the server draft must stay deleted. Repeat with a second
tab holding the same draft under its server ID: a delayed save from that tab must
not recreate the discarded working copy. Repeat after Undo revives the draft:
the old tab must not overwrite the restored copy even when revisions match.
A newly composed reply still saves.

Open a synchronized standalone draft by link in a second browser and delete
it from the first. The second composer reports that the draft is unavailable.
If the compose link has no history to return to, Send stays disabled and its
tooltip explains why.

For offline replies, use a received email so recipients come from its contacts.
Type a reply, leave the thread, and reopen it while still offline; repeat both
immediately after typing and after waiting for autosave. The reply body and
recipients must remain, including after reload. Delay local draft discovery while
the cached thread is available: the reply editor must wait for the recovered
draft before it can accept edits. When several local replies target the same
message, reopen the most recently edited draft. This exercises the real form-to-
storage boundary as well as queued saves; plain hand-built save inputs alone
do not cover it.

Explicit sign-out warns before removing unsynchronized local drafts and files.
Cancel must retain them; confirm must clear them and fence in-flight work so the
next account cannot see them. If local storage cannot be inspected, sign-out must
still offer a warning and a way to continue. Do not verify this by deleting real
user drafts; use disposable drafts in an isolated test session.
The three-dot button beneath a body reveals quoted content and a trimmed
signature. Plaintext and Macro Markdown use the existing Markdown renderer;
Macro Markdown messages retain document mentions. Ordinary HTML bodies use an
open shadow root: Playwright text locators can reach them, but a card's ordinary
`innerText` or `querySelector` does not traverse that root.

### Read receipts

Read receipts default on per inbox (see [Settings](settings.md#email-read-receipts)).
Tracked sent messages show an **open count** beside the date. Click or tap
it for paginated activity, with each request's timestamp and a coarse device
hint. Unnamed opens show **Unknown reader**; recognized proxies always show an
unknown device. The panel explains: “Opens can be automatic image loads, so they
don’t prove the email was read.” Earlier aggregate
counts remain historical totals; no event rows are invented for them.

**Read receipts**, below **Reminders**, is a full Mail view ordered by the newest
recorded activity. It reuses the regular thread rows, filters, keyboard
navigation, split behavior and phone sidebar. Repeated events for one thread
produce one row with that thread's newest activity timestamp. The view lists
new detailed events; older totals remain on their messages.

The full view lists activity for selected owned/delegated sending inboxes. Message
history is visible through current ownership, direct sharing or team access,
with no separate opt-in; each read checks relationship access again. A public
link does not show receipts. Authenticated Macro opens show the reader's current
name only when the received copy is in their own or delegated inbox; the server
enforces that membership. External image
requests stay unnamed. Sender views do not count. The public pixel stores no
raw user agent or IP address. It stores only a coarse device and whether a
recognizable proxy fetched the image. Repeat image requests within five seconds
count once; named opens deduplicate per reader within five seconds. Events and
aggregates commit atomically; mixed-version writers remain in historical totals.

Turning tracking off stops adding pixels to new messages. Existing message
statuses and recorded history stay visible through current ownership, direct
sharing or team access.
Macro suppresses the tracking pixel in its message view and records an
eligible recipient's visible, expanded message through an authenticated request.
Sender-owned copies, self-CC copies and shared-only copies do not record opens,
and quoted replies/forwards remove the pixel. External mail clients may proxy
or cache images, so their repeated reads may not reach the receipt service.

Verify using test inboxes: open a recipient's copy, check the sender's count,
history and full view, then confirm sender/shared-only views do not add events
or expose private receipts. Test desktop and touch layouts, keyboard opening
and dismissal, and a thread already open in another split.

Sending a reply from an inbox thread marks that thread done but stays on it;
its Send button's tooltip says **Send and mark as done**. Pressing `e` on a
thread that this view's send marked done opens the next email without marking
anything else (elsewhere `e` on a done thread does nothing).
Send and mark done (Shift+Cmd+Enter) and Mark done open the next email, counted
from where the thread sat when it was opened (a reply draft lifts its thread to
the top of Signal while it is written). If the user has already moved to
another thread when the send finishes, the replied thread is marked done
without navigating; Undo before then leaves it in the inbox. A delivered send
keeps the thread done. If the send fails after it was queued, or is cancelled or
restored, the thread returns to Inbox; verify this for Gmail and Outlook.
Sending a message shows it in the open thread immediately, while delivery is
still pending. It stays visible, with its sent time, until a thread read shows
the server's copy delivered: the copy the server holds through the undo window
has no date, so it replaces the one shown only once it reports a problem with
the send (Delivery could not be confirmed, a rejected send). A read can show that held copy
before the send's answer names its id; the thread then keeps one card, taking
the held copy that is new since Send, from the send's inbox and replying to the
same message, as the send's own until the answer arrives, when the card moves to
the server's id in place. Failed delivery removes that message and restores the reply
draft; a successful Undo Send removes it and reopens the draft. This temporary
thread display uses the existing REST delivery path. A scheduled reply (Send
later) never shows this way: the thread shows the server's copy, a draft until
its time, even beside a reply sending to the same message.
Until it is delivered, a sent message sorts at the time it goes out, the end of
its undo window; before the server accepts it, it sorts after everything the
thread shows. Send two replies a few seconds apart: they stay in send order
through both deliveries. Mail that arrives during a reply's undo window sorts
above the reply and stays there once the reply is delivered.
Sending must leave the new message's reply composer closed. After delivery,
focus belongs to the sent message card in the same thread pane, even while
the thread refresh is still pending, unless the reader opened another reply
box since Send: the card above the sent reply folds and closes the first
composer, and the box opened since keeps the keyboard. Replying again requires clicking Reply
or using a reply shortcut. While a reply is sending (from Send until its box
closes), its box can't be typed in, so on desktop Send moves the keyboard to the
card of the message it answers, and back to the box if the send is refused. A
reply shortcut or a Reply, Reply all or Forward pressed on that message then
answers the reply being sent: once the send is accepted, a box of that kind
opens under the sent reply and takes the keyboard.
Sending a new email opens its thread with the message already shown as sent; it
must not show the draft or the composer's loading skeleton first. The thread opens by the
server's id: a new email sent before its draft's first save is confirmed (paste
the body and press `Cmd+Enter` at once, from **New**, `Create` → `Email` or
`Cmd+K`) stays in the locked composer until the server accepts the send, then
opens the thread, never the not-found page. An Undo that restores the draft, or
leaving the composer, cancels that navigation; an Undo too late to stop the send
does not.

After a send is queued, its notice offers `Undo`. Undo restores the
sent envelope and editable content, including when the reply used another inbox;
a slow background refresh must not keep the restored editor disabled. Write a
second reply to the same message during the undo window, then undo the first
send before the second reply's initial save reaches the service. The editor keeps
the second reply and says it was kept. Verify both drafts were saved and reload
the thread to check that it opens the newer reply.
A rejected send reports failure and restores its original reply editor if it is
still mounted.
A failure from an older, unmounted editor must not overwrite a newer edited reply.
A presentation or refresh error after successful delivery is not a reason to send
again. After the undo window and provider acceptance, send finalization supplies
any missing delivery timestamp before publishing the realtime update. The cached
Sent list must therefore admit the message without waiting for Gmail inbox sync
or an online visit to Sent. Verify by sending from another Mail tab, receiving the
final sent update, then switching offline and opening Sent. Existing provider
timestamps and timestamps from repeated finalization remain unchanged; an unsent
or cancelled draft must not acquire Sent membership.

**Send** always persists new messages, replies, and forwards for Gmail and
Outlook in device email storage; no outbox feature flag is required. This works
with either thread read transport, including when normalized-cache
initialization has failed. Recipients, inbox, sender alias, body, displayed
signature, and attachment references are frozen under one attempt ID. Completed
uploads are required; adding files offline is unavailable.
Send a reply, then reply again in the same thread at once, before the first is
delivered, and send that too. The second waits on this device and goes out
after the first; neither composer shows a sync failure or **Failed to save
draft**, including when a save was still in flight as you pressed Send.

**Send Later** schedules the saved draft through the schedule endpoint instead
of the outbox. It shows **Email scheduled** with the send time, **Undo**, and
**View message**; the message stays a draft, is listed under **Scheduled**, and
opens with **Scheduled for …** and **Cancel**. Cancelling leaves it an editable
draft. For a scheduled reply, use **Reply** on the original message and try
to type while the editor is locked. Use **Undo** on **Email scheduled** and
verify the original text is editable again; no toast confirms the Undo.
The kept-reply notice requires a newer working copy.
Sends scheduled through the outbox before this change still show in the status
panel with **Cancel**.

An authenticated app-level dispatcher submits online immediately and retries the
same attempt independently of unrelated draft, archive, and property mutations.
An online send shows **Sending…** with **Undo**: a new message opens its
conversation and a reply closes its composer, and the message appears as sent
there immediately, before the server or provider confirms it. Once the server
accepts the send, **Undo** stays on offer until the server's undo deadline (the
accepted attempt's `sendTime`), not for a fixed client duration. It is one
notice that stays on screen until the send ends and changes in place: **Undo**
leaves at the deadline, and **Sending…** then becomes **Email sent** only after
delivery; it never closes and reopens while the send is in motion. A send
that makes no progress for 30 seconds (retrying, or waiting on sign-in) lets
its notice expire, and a new one follows it once the server accepts it. After
the undo deadline, a send with no progress for 30 seconds shows **Still
sending…** while confirmation continues; a local timer never says **Delivery
unconfirmed**. Repeated unchanged status polls
must not restart that deadline; a later confirmed delivery becomes **Email sent**.
This holds
when another Mail tab delivers or cancels the send first, and a cancelled reply
still returns its thread to Inbox. When the server cannot say how such a send
ended, the notice closes. A send that fails after it was queued turns the
notice into a persistent **Email failed to send**, and **Delivery unconfirmed**
reports a send the provider did not confirm. For IMAP, a typed connection failure before any message-body byte after one fresh retry ends as **Email failed to send** and
releases the next draft on that link. A generic service outage or a lost reply
after DATA stays unconfirmed and must never automatically resend.
An offline send shows **Email
queued to send**, which expires as usual, and returns to the email list; once
the send goes out a **Sending…** notice follows it the same way. The status panel shows a send only while it waits on this
device (**Queued on this device**, or **Waiting for a connection.** once an
attempt could not reach the server), needs attention, or is scheduled
(**Scheduled**). On phones the panel sits below the safe area and the floating
header. Only one active send can own a draft across tabs; queued composers
remain read-only.

IMAP send refusals name a sender, recipient or message refusal when the server
gives that evidence; a recipient refusal names the address from the loaded
message, and no accepted recipient receives the body after another RCPT is
refused. A sender refusal points to the sending address in **Settings →
Email**. The send is marked failed, with details in the conversation or Drafts,
and needs a deliberate recovery. Without a provider reason the status reads
**This message was not submitted. Try sending again.** The failure toast has no
automatic timeout: **Maybe later**, close or swipe it away on a phone to dismiss
it for that attempt, and the conversation and Drafts keep the details and
recovery actions, including on a phone with one visible toast slot.

Queue independence: a delayed autosave or send on one draft must not block a
different draft in the same inbox. Read/star/archive and similar commands retain
their accepted order only when they touch the same message; a delayed command
still blocks its later overlapping command until it finishes. Verify independent
drafts, edits/reschedules/cancels of a quiet synced draft, and terminal command
release without treating a queued or uncertain send as delivered.
For a long conversation, one organization action keeps one result and remains
pending until its message updates finish. A successful tail must not hide an
earlier failure, including after reconnect.

Queued sends remain visible in **Drafts** and their conversation with a persistent
status and **Cancel** action. A failed send says why when its draft does: it
changed in the mailbox, the provider rejected it or could not save it, or access
to the inbox changed. A never-attempted send can be cancelled offline.
If admission may have reached the server, **Cancellation pending** keeps it locked
until the server confirms cancellation. A definitive inbox-access rejection of
the first submission permits restoring the saved draft locally. Verify this still
works after reload without a cancellation request to the inaccessible inbox.
A lost response followed by an inbox-access error must remain locked. Once delivery starts, cancellation may
be too late. Confirmed cancellation automatically restores the working copy,
including after navigation or reload. Restoration and removal of local send
authority commit together. It preserves newer edits and fences callbacks from
before cancellation; older autosaves cannot overwrite or delete the restored copy. A failed queue attempt retains recovery content;
cancel it before restoring and sending again. The server starts the undo delay
at first admission, so reconnecting does not consume that delay while offline.
The send toast's **Undo** works after navigation closes the composer. It shows
**Cancelling send…** until the server confirms, then **Send cancelled**, and
restores the draft only after that confirmation. Once recovery has restored a
confirmed send, a failed status read still leaves Undo able to confirm the
cancellation, and a journal or status read that fails during the wait is
polled again until the deadline. Once the server confirms, Undo never says it
failed: if the draft cannot be restored or reopened on this device, it shows
**Send cancelled** with "Your draft is in Drafts", and a second click does
nothing. The reopened reply, forward or new message looks as it did at Send,
with a quoted or forwarded message folded or shown as it was (a forwarded
message hidden at Send, which a forward still sends, reopens folded and keeps
the draft a forward after a reload), and takes the
keyboard with the cursor at the end of what was written (above the quoted
message), so typing and `Ctrl`/`Cmd`+`Enter` work without a click. A click
or tap on another control, `Tab` or `Escape` after pressing Undo, even before
the server answers and the draft comes back, keeps the keyboard where the user
put it, such as the send-time picker, which stays open; a second press on Undo
does not. A reply scheduled from a box, even a saved one never edited, keeps
that box through the schedule and its Undo: the thread reading the draft again
does not reload it under the user. So does a box whose send-time menu was
opened, such as one reopened from the Draft row while Undo restores the draft:
the restored copy does not close the menu. The open
conversation reads the thread again, so the cancelled message never stays
visible as sent beside the restored draft. If another reply to the same message is already open and edited,
its editor stays open when the cancelled card disappears. Undo shows a notice
that it kept the newer reply. The restored draft carries the server's advanced
generation, so it can be edited, sent again, or discarded. Cancellation that
cannot be confirmed in time, an expired undo window, and failed cancellation
each display a notice. Delivered attempts remain complete even if the sent
message is later deleted from the provider.
After Undo, delay the accepted cache record's refresh: the newer restored draft
must still reopen with its body and attachments. A later confirmed send must still
prevent reopening that older draft.

In local backend tests, delete a message after acceptance and during uncertain
submission. Its body, attachments, delivery job, and reconciliation identifier
must remain intact. After cancellation, the deferred deletion must not delete the
restored draft or a subsequent send, even when the provider ID stays the same.

If an approved attachment is no longer available before delivery, the send stops
with a failure so the draft can be restored and reviewed. It must never silently
send a smaller attachment set. An interrupted worker can retry preparation, but
after submission may have begun it only checks Gmail for the original Message-ID.
An unresolved outcome shows **Delivery unconfirmed** with **Check status**; it
remains locked and is never automatically resent. A confirmed Gmail match marks
the original attempt delivered. A definite preparation failure or provider
rejection allows cancellation and draft restoration.

When Gmail sync imports a delivered message before recovery completes, recovery
keeps the Gmail-synced conversation and the original local message ID. Links to
the now-empty draft conversation redirect for users with access to that inbox.
Sharing only the old conversation must not grant access to the destination.
Existing properties and reminders on the old conversation stay attached to it.

Switching an existing draft's sending inbox while offline must send from the
selected inbox after reconnect, even when the intermediate draft save is still
queued. Uploaded files remain attached. Forwarded and imported provider attachments retain their source-inbox access checks.
Provider-bound drafts use the explicit inbox-transfer flow. Accepted Outlook
sends remain owned by its provider coordinator; ambiguity is reconciled there.
Choosing another inbox saves the draft first. The service refuses to move an
Outlook draft while that save is still being written to Outlook, so the move
waits for the write (up to 30 seconds) and asks again with the same operation:
From keeps the chosen inbox. A refusal with no write in flight (a Gmail draft),
a write that ends in a conflict, or a write still running after the wait cancels
the move with **Retry inbox change**; a refusal of a draft whose write has just
finished is asked once more first. While the draft's move is unfinished or
waits on a decision (**Keep original copy and continue**), the From menu greys
out the other inboxes' addresses; another address of the draft's own inbox can
still be picked and is saved as the sender.

Verify: queue a new message and a reply offline, close and reopen the app, and
check their persistent status and read-only content. Cancel one before reconnect
and confirm its send mutation is never issued. Reconnect the other and check
that one stable attempt is replayed even after a lost response. Also test a
cancel racing admission, unavailable local storage, and a pending upload.
Send a standalone message, let it open its thread, then use the toast's Undo and
confirm the original draft reopens. Repeat after delivery starts and check the
visible failure notice. Cancel a draft-only thread and check it returns to Drafts
without requiring another save.
Restore both a standalone draft and a reply, then edit and save without reloading;
confirm the original content is visible and no "Sent with Macro" line appears. While a
standalone send is queued, verify sender, recipients, subject, body, attachments,
signature, formatting, schedule picker, delete, and Send remain disabled. Only
Cancel may change the queued send. The disabled reply Send action explains
**Queued to send. Cancel the send before editing.**
Open the formatting ribbon before queueing
and verify it disappears while locked. Repeat after reload and restore in the
same mounted composer; no schedule proposal should survive the queued state.
Drop an inline image while queued and confirm no upload or insertion occurs.
Queue the same draft from another composer while its link editor is open;
the link editor must close. Repeat while image conversion or file upload is
pending and verify completion does not insert content into the locked body.
While a
reply is queued, click Forward on another message and confirm the queued content
and recipients stay unchanged. Race Send from two tabs and confirm only one
active intent exists; cancellation must not leave a second send queued.
Queue Send before the latest edit reaches the server. The send journal takes
ownership of that exact local revision. After cancelling, edit the restored draft before reconnecting and verify those later
edits still sync. Repeat across tabs: a newer local edit racing Send must block
the stale submission, and old send cleanup must preserve a restored draft and
its attachments. Logout should warn about queued sends even after their original
local working copies have been retired; it must not claim to cancel server sends.
Reload a thread after its reply reaches the provider but before the browser
receives the send response. The open thread shows one sent reply and leaves
the composer collapsed. The outbox holds the local reply until the send
settles. Reload again just as the reply is delivered: another tab can deliver
it and empty the outbox before this page reads it delivered, and the sent reply
must stay shown until the thread read shows the server's copy, never vanishing
and coming back. Cancelling an unsent reply makes its restored draft editable again.
Approved local sends survive sign-out, are hidden from other accounts, and resume
only when the same account signs back in. The status panel also lists failed,
unconfirmed, and scheduled server attempts from other devices, with pagination. A
visible tab reads them every 10 seconds while a send is in motion (queued in this
browser, accepted and due, or sending) and once a minute otherwise; a hidden tab
does not read and catches up when shown. So a send from another device can take
up to a minute to appear in an idle tab; a send from another tab of the same
browser reads at once. Cancelling one must
preserve this device's unsynced edits. A malformed or newer-version journal record
shows a recovery warning, retains its recognizable draft locks, and does not stop
unrelated valid sends. Reconnecting an expired email account requires **Check
status** to resume a paused local attempt.

New messages and replies persist a local draft identity before Send; an ordinary
autosave does not need server acknowledgement when the frozen message and
completed attachment references are available locally.
GraphQL draft saves automatically retry only network failures. GraphQL errors,
including internal, invalid, and unauthorized errors, fail the mutation and
release the queue. The local working copy offers explicit Retry. Send and Send
Later capture the latest local revision and completed attachments for offline
delivery.
A successful save response with an invalid cache identity binding still commits
its normalizable server data and reports a cache diagnostic without replaying
the mutation or asking the user to save again. If that response also cannot be
normalized, the attempt stops retrying and reports a permanent cache failure.
If a queued GraphQL save is permanently rejected after reconnect, the draft status
offers **Retry** using the original draft handle and latest locally saved content.
Further typing saves locally without retrying the rejected write. Verify that
pending attachment bytes survive reopening and that a reply stays in its
conversation.
An already-sent rejection after reconnect follows the same path as an immediate
already-sent response: cancel pending autosave, announce that the email or reply
was sent, then keep any text the sent message lacks as a new draft (saying it
was not sent), or else leave the sent draft. Edits made meanwhile count toward
that text; autosave, Send and the From switch wait until the composer has
settled it, and it must never offer Retry for that draft. A discard pressed
before it settles takes precedence: no notice and no kept draft, even when its
delete fails, because the draft was sent either way. A composer that closes
first shows nothing and keeps nothing: the text the sent message lacks is lost,
a known gap, since the queue drops the refused working copy.
Verify this in standalone and reply composers, including a queued edit awaiting
its debounce and a failure racing the first identity read. A settlement for a
previous or different draft must not clear the current editor.
Repeat with the composer closed before reconnect: terminal queue failures must
refresh the saved thread and list queries without requiring an open editor, so
an already-sent draft does not remain in Drafts solely because nobody observed it.
With cached inbox metadata available before viewer information loads, saving a
new offline draft must still create its Mail thread. The selected inbox supplies
the owner, including delegated inboxes. If that account metadata is unavailable,
the save must fail before queueing; retain the editor content for a later retry.
While an already-visible account catalog is refetching, saving and sending must
retain the selected inbox's owner and draft setting, including delegated inboxes.
The primary inbox must remain selected even if it is not first in the catalog.
Repeat with that refresh unanswered, then switch accounts: the previous viewer's
inboxes must no longer be available.
Test this with a previously saved draft as well as a new one: a queued edit must
block REST scheduling until a save commits. With an earlier mail change in
flight, click Schedule send once. The composer stays pending until its save
commits, then confirms the schedule. When synchronization is blocked, it keeps
the chosen time so the user can submit again. Reopening a cached draft while
offline must retain its uploaded attachments and confirmed scheduled time.
Open a reply draft while its durable identity read is still pending: REST lifecycle
reads and attachment actions must wait for confirmation. Editing keeps the seed ID
as a handle; a committed cache read or save unlocks server-only actions. A failed
identity read must not mark a queued draft committed. Verify an autosave failure
shows one notice in both standalone and reply composers. If the live mail transport
switches to GraphQL while the editor is open, queued saves must still adopt their server
identity after settlement without replacing the editor's current text.


With the persistent GraphQL Email cache enabled, a new standalone draft saved
offline appears immediately in Drafts and the other matching Mail tabs, including
date-grouped lists, but never in Inbox, before or after reconnect. On Gmail and
Outlook alike, a draft brings its conversation into Inbox only as a reply to
received mail; draft-only and sent-only conversations stay in Archived. A draft
changes a conversation's preview, read state, and sort
time according to that tab; discarding it restores the remaining conversation's
metadata. `Showing cached mail` still means only synchronized and locally created
items are available.

Verify the durable lifecycle: create a standalone draft offline, enter recipients,
subject and body, close the composer, then restart while still offline. Open it
from Drafts and confirm its content and sending inbox; edit it again. Reconnect
and check that exactly one draft remains and the open editor keeps any new text.
On a cold app start, reopen a local draft thread before another GraphQL query has
initialized the cache. Its subscription must observe settlement and adopt the
server ID. If its identity read fails, or the cache has not answered it within
a second, the thread is read from the server without storing the answer until a
later cache event resolves it: a local handle comes back not found, which the
view ignores for a draft the outbox still holds, and nothing is cached over the
draft. A positively identified local draft is never sent to the server. To
check the fallback, hold the tab's cache reads (drop `read` and
`read-records-by-keys` requests to the cache coordinator) and open a thread from
a message reference: it must load within a couple of seconds.
Keep a reopened offline draft open while reconnecting: the composer must remain
mounted when the local thread handle resolves to its server ID. After syncing,
reopen the original local thread URL and confirm the composer still loads; then
open a different thread and confirm the previous draft is not shown there.
Reply from a different sending inbox, save, and reopen the original conversation:
its original messages must remain there even if the reply belongs to a new thread.
Repeat after changing the sender on a saved reply; neither conversation may become
an alias for the other.
Throttle the next email's response while navigating within the inline detail:
the previous subject and composer must disappear during loading, and the new
thread must not be marked read using the previous thread's sending inbox.
Make multiple edits while offline, reconnect, wait for syncing to finish, then
send. Repeat after refreshing with queued edits: the first attempted save must
recover its server identity and let newer saves complete, rather than leaving
Send permanently blocked by "Draft still syncing".
After restarting offline, reconnect and visit Signal and Drafts. The queued draft
must stay visible when the first server list arrives, including in date-grouped
views, until its save settles; it must not briefly appear and then disappear.
Repeat with discard before reconnect, including a save that was already attempted
before connectivity dropped. The discarded draft must stay absent after restart
and reconnect. Opening through an older local thread link must reach the same
server thread after synchronization. Repeat with an existing reply and confirm
that other messages, attachments, and the Sent preview remain intact.

Attachments require connectivity: adding files offline is refused in both composers.
Existing attachments stay visible and preserved while offline, but Send and Schedule
send require reconnection for any draft with attachments. Online, clicking Send before
a save debounce finishes must start or continue uploads; a queued save's confirmation
must also resume pending uploads after reload. Pending or failed inline image/video
uploads block Send and Schedule send until they have durable URLs or are removed.
An inline image cut and pasted elsewhere in the body, or copied into another
editor, while it uploads must unblock Send once that upload finishes.

Queued sends survive query-cache recovery in independent account-scoped storage,
retaining their original attempt IDs, frozen bodies, attachments and cancellation
requests. After cache loss, status reconciliation must reuse that attempt identity;
it must not create a second delivery.
Cancel a reconstructed send while its original HTTP request is delayed: the draft
must stay locked until the server confirms cancellation, even if recovery's status
lookup found no attempt. A fresh queue entry cannot prove the original was never tried.
Repeat while the general GraphQL queue is blocked on an unrelated mutation;
Outbox submission and cancellation must proceed independently.
After durable reply Undo, delay the restored working-copy read until UI callbacks
finish, then edit and send again. New edits must save using the restored generation.
Repeat provider draft sync followed by trash and a new explicit Send: a delayed
Undo for the trashed send must preserve the newer send's schedule and body.
Restart after persisting Cancel but before submitting it: app-shell recovery must
finish cancellation and restore the draft atomically. Repeat with no email view
mounted. Reset the actual WASM cache and verify the independent send journal,
approved body, attempt ID and draft reservation remain intact.
Cancel and Restore must win over a delayed Send completion in both composers. Start
another send after restoration, delay its preparation, then release the old response:
the newer send must remain locked until its own preparation and delivery finish.
Restore while an editor is still connecting and verify that its text, HTML, or
empty body survives initialization. Leave a reply attachment picker open, start
restoration, then finish picking a file: the delayed callback must not change
attachments until restoration completes. Existing attachments must stay intact.
Trashing a thread may cancel unsubmitted scheduled drafts, but must preserve
submitted and delivery-unconfirmed claims. It must not make either send appear
cancelled or allow a second delivery while the original outcome is unresolved.
Resizing media must stop immediately when an editor
locks, including an active drag and a pending debounced resize. Open the GIF
picker before the lock arrives: it must close, and a pending selection or
deferred opening must not insert content into the locked draft.
Keep an oversized-file link confirmation or upload pending while another tab
queues the send, changes the inbox, or restores the draft. Its late completion
must leave the uploaded files private and the draft body unchanged. Restore a
queued reply while Send and mark done is waiting for the next page: the delayed
completion must not archive the restored thread.

With GraphQL Mail enabled, discarding the last draft in a thread must remove the
thread from every local Mail view, including after queued replay. Discarding a
standalone draft from its composer returns to the previous list at once, even
while a save or the deletion is still on the wire, including offline. The
deletion finishes in the background; a failed deletion reports **Failed to
delete draft** and keeps the draft. No empty **[No subject]** thread may show
in between. Check both the toolbar trash button and the mobile Delete Draft
action, including after a pasted image leaves a save pending.
Clearing every field of a draft deletes it. Edits made while that delete is on
the wire, such as re-adding a recipient during a slow Outlook delete, must save
to a fresh draft (or the same draft when the delete failed) and never report
**This draft session is no longer active**. Verify with the delete request
delayed and with it timing out.
In Email's inline detail, deletion closes the detail and preserves the current
mail tab and filters; it must not navigate split history to an older composer.
Discarding a reply draft must preserve the remaining conversation. A previously
cached thread that the server no longer has must leave the lists after opening it or receiving
a 404 while changing its labels; a cached record must not override the server's
not-found response. Check the same behavior after REST discard. Offline/network
errors alone must never evict a cached thread. An open thread the server answers
404 for stops polling `email/threads/<id>/operations`; transient failures keep
polling.

Choosing or clearing a send time is local preparation only. The composer remains
editable and autosaves normally, shows **Scheduled send: ...** (the time and the
viewer's timezone, e.g. **Sep 25 at 8:00 AM EDT**) in a bar attached
below the composer (a strip along the bottom of the message card for replies), and
performs no schedule, unschedule, archive, or delivery request. The bar's **Cancel**,
at its far right, clears the local choice; the clock's tooltip reads **Schedule send
time**. Closing the clock's menu with `Escape` or by choosing a time puts the
keyboard back on the clock; Tab or a click outside leaves it where it went. The clock and
primary arrow remain icon-sized; the clock turns accent-colored when a time is
selected, while the primary action's accessible name and tooltip change from
**Send email** to **Schedule send**. Clicking it or pressing `Ctrl`/`Cmd`+`Enter
runs the same validation and is the only initial scheduling commitment. A selected
time that has passed is rejected at submission rather than falling back to immediate
send. Touch toolbars keep the summary inline beside their icons, with Cancel next to
the time; when space is tight, that summary truncates or wraps separately from the
fixed icon group. The
former picker-auto-commit behavior was a defect and must not be restored.

Only a successful scheduling response or authoritative lifecycle reconciliation
shows **Scheduled for ...**. Confirmed scheduled composers are content-locked.
Picking another time creates a local proposal while the original remains active;
the bar continues to show the original time plus the proposed replacement and
explains that the original remains active. **Update schedule** commits the proposal.
Clearing that proposal does not cancel the original. **Cancel schedule** is a
separate explicit action, and only its
confirmed success returns the message to an editable draft. Failed schedule,
update, or cancel requests retain the user's local intent and last authoritative
time, and never fall through to immediate Send. Once the service has cancelled a
schedule, failing to put this device's copy of the draft back never reports a failed
cancellation: **Cancel schedule** unlocks the composer with the text it holds, and
the **Email scheduled** notice's Undo still reopens the draft, saying **Schedule
cancelled, but the draft could not be reopened. Check Drafts.** only if that fails too. At narrow split widths the bar's
label truncates while Cancel stays at its far edge; the bar never covers discard,
attachment, formatting, the clock, or the primary action. Reply recipients
cannot be edited or dragged during a confirmed schedule or active delivery mutation.

Gmail scheduled delivery failures replace the time summary with **Send failed
before delivery** and **Restore draft**. A rejected Outlook schedule shows the
provider rejection and **Retry send**. Use **Cancel scheduled send** to clear the
rejection and edit the draft. Restoration cancels delivery before unlocking the
message. **Delivery unconfirmed** explains that the email may already have been
sent and offers **Check status**; it never offers restoration or automatic resend.
The time picker stays disabled for failed, sending, and unconfirmed deliveries.
Preparation that has not reached provider submission remains cancellable, including
after its due time or a retry delay. Verify both standalone and reply composers,
including a status refresh whose scheduled time is unchanged and a failure arriving
while a replacement time is selected.
Block the REST lifecycle read while GraphQL loads a failed scheduled draft. It
must still show failure recovery and keep the time picker disabled; GraphQL
provides both the scheduled time and delivery status.

When verifying, use an intercepted or isolated delivery fixture: choose a time,
confirm that the editable **Scheduled send** preview makes zero delivery calls, then use
the primary button and `Ctrl`/`Cmd`+`Enter separately to confirm exactly one schedule
call. Reopen a confirmed schedule to exercise proposal/update and explicit cancel.
If a later lifecycle refresh fails, the confirmed result remains in place; stale
observations must not undo it or create a recovery draft after a failed inbox move.
Reconciliation resumes when a fresh poll or event-driven read succeeds.
If scheduling succeeds but marking the thread done fails, the email remains
scheduled and a notice explains the separate failure. Check the confirmed time
before retrying; do not treat that notice as a failed schedule.
Keep a scheduled composer open through its due time when verifying the flow. It
reconciles on email events, tab focus/reconnect, cross-tab schedule changes, and a
short due-time poll. Confirmed delivery closes or disables the old composer and
stops autosave/delete against the sent ID. Text from an edit that raced delivery
is preserved as a new unsent draft, never submitted with the sent message ID.
Recovery re-uploads local attachment files and restores forwarded attachments.
Remote-only draft attachments cannot be copied after the original draft is gone;
their pills are removed and a notice asks you to attach those files again.

The fallback **Draft could not be saved** toast keeps **Save as new draft** as its
only action, with an accent-colored draft icon, a desktop close icon, and mobile
swipe dismissal. Dismissing the toast does not save the draft or resume autosave;
keep the editor open to preserve its unsaved contents.

A successful initial schedule shows an **Email scheduled** notice whose description
gives the full send time, with secondary **View message** on the left and primary
**Undo** on the right in their own row below it; a rescheduled email shows
**Email rescheduled** with **View message**. Undo cancels the captured draft in
the captured inbox and restores its editable body, envelope, and attachments; it must
not overwrite a newer reply. View message opens the scheduled thread, or scrolls an
inline reply back into view. The notice and its Undo stay while the thread opens
after the schedule, on a phone too: the composer there starts from the schedule
just made, even when its first read of the draft predates it, and raises no
**Email scheduled for … Cancel the schedule to edit.** alert, which is for a
schedule made in another tab or device. A schedule cancelled or moved from
another composer before its notice shows (while the thread is being marked done)
gets no notice; once cancelled, the composer that scheduled it, reply or not,
stays open and editable. A schedule moved on another device while its notice
shows keeps the notice and its Undo.
The Email view's **Scheduled** tab lists only server-confirmed scheduled drafts,
soonest first across the selected inboxes, as ordinary email rows: the recipients,
subject, and snippet, with a clock-and-time badge (for example **Tomorrow, 2:12
PM**) in place of the row's date; hovering it gives the full date, time, and
timezone.
Opening a row previews its thread like any other email; cancel from the opened
message's bar. Search and filters are hidden on this tab. Immediate-send undo-window
queue rows are not scheduled drafts and must not appear.

With the new app views enabled, mobile and tablet Email use a floating, horizontally
scrolling row of those tabs, with `Open email filters` at the left. The rest of the
view is the email list, which scrolls beneath the header and supports pull to refresh
and swiping left to mark emails done in Signal and Noise. The filter button opens a
glass bottom sheet for status, done, attachment, calendar and tag filters, plus an `Inbox`
section when the user can pick one: `All inboxes`, any set of inboxes as checkboxes,
or one alias, which replaces the inbox selection.
`Clear all` resets those filters and the inbox selection. Desktop keeps its sidebar,
single-row header: title (with Signal/Noise tabs beside Inbox), inbox/filter
controls, reading-pane option, New, and an expandable Search icon. At 640px or
narrower, the list header shows Signal/Noise, the reading-pane toggle, and Search;
outside Inbox, the mailbox title replaces those tabs. Its outlined
`New` button also sits directly
below the sidebar title, above a flat, outlined **Accounts** group with the same
control background. Its selector shows
the current account or `All inboxes` and opens a single-select dropdown of linked
accounts and aliases. `Connect another account` starts the add-inbox flow from
the group's separated footer. On desktop, `All inboxes` uses the shared avatar
group to overlap the first two account portraits with a separator ring; aliases
do not repeat a portrait. A single selected inbox shows its own portrait.
`New email` prefills From with the selected inbox, or the primary
inbox when All inboxes is selected; reopening a draft keeps its saved sender.
The From menu groups each connected inbox with its verified Gmail send-as aliases.
Another address of the draft's own inbox is an ordinary edit: it saves like typed
text and never locks the composer. Only a pick in another inbox locks it while
the draft moves. In a composer that stays open (the new-email page), the
keyboard returns to From once it is editable again, unless the user has moved
focus elsewhere; a draft opened from its thread follows the move to the
destination thread instead. The menu is never wider than
the screen; its rows wrap so each whole address shows, while From itself cuts a
long address short with an ellipsis.
Replies default to an address on the thread's own inbox: preserve an outgoing
message's From, otherwise match To before Cc/Bcc (prefer an alias within each
recipient group). A manual choice or saved draft takes precedence over late
account refreshes. Reply-all excludes the inbox's primary address and its aliases.
Aliases are scoped to their owning inbox, even when two inboxes share an address.
A failed alias lookup for one inbox does not hide other inboxes' aliases. An
invalid or unavailable selected alias is rejected on save/send, never silently
replaced with the primary address.

The sidebar and mobile inbox picker also list aliases beneath their inbox, as
address filters rather than accounts: an `@` glyph instead of a portrait, an
`Alias` label, and `alias of <inbox>` in the accessible name and tooltip. Gmail
can add a verified alias on its own (for example a Gmailify or "Check mail from
other accounts" address), so an alias must never look like a connected inbox.
Selecting one scopes mail to that inbox and the exact address in From/To/Cc/Bcc;
search candidates are checked against the same GraphQL scope. Search and Reminders
automatically advance nonmatching candidate pages until a match or exhaustion;
while alias membership is loading, wait rather than treating it as an empty inbox.
Refresh retries both search and alias membership. A failed retained membership
lookup shows an error without discarding already-confirmed rows. If a saved alias
disappears from the catalog, the primary address must not look selected; use
`All inboxes` or choose an available address to clear that scope. Scheduled mail
matches its saved sender. `All inboxes` clears both the inbox and alias selection,
and the selection survives reloads. Aliases never count toward multiple inboxes:
with one inbox and aliases there is no `All inboxes` row, the inbox is the
selected row, and choosing it clears an alias selection. Selecting an alias is a
filter, so it adds the `from <alias>` header picker, the mobile Inbox section,
and `All inboxes` until the user clears it. To check without sending real mail, open
both pickers, select an alias, switch to the primary address, reopen a saved alias
draft, and confirm the address remains unchanged. Alias discovery uses
`MailAccounts`, draft saves use `saveEmailDraft`, and delivery uses
`sendEmailAttempt` for durable delivery or `sendEmailMessage` for foreground
GraphQL delivery; the existing undo-send window still applies. Verify an alias
through offline queueing, reconnect, and Undo: it must stay attached to the
captured inbox and must never fall back to that inbox's primary address. Existing
queued sends created before alias support must still replay with the same attempt
identity.

If an explicitly selected sending inbox is unavailable, Send reports
`Unable to find linked email account. Select a sending inbox.` without delivering
through another account. The From picker stays available as `Select sending inbox`,
including when only one linked inbox remains. On mobile, expand `Cc/Bcc, From:`
to choose the sender. Selecting an available inbox clears the error and allows
sending; the picker never displays another inbox as selected before that choice.
With no explicit selection, an unavailable primary still falls back to
the first linked inbox.
The desktop account dropdown marks the selected inbox with a checkmark. With
exactly one connected inbox and no alias selected, the selector displays its
address and omits `All inboxes`; the mobile filter drawer has no inbox section. The
touch sidebar keeps its existing account rows and shows up to four before
scrolling independently. With many accounts, scroll to the last inbox in the
dropdown and check that selecting it updates the selector and header filter.
Selecting one inbox also shows `from [email address]` beside the list title.
The address is a borderless ghost dropdown with the title's font weight and a
consistent 14px font size at all widths; `from` is 12px. Both align to the title's baseline, without
a tooltip or a separate clear button.
Its single-select menu includes `All inboxes`, which clears the account selection
and removes the filter; choosing an inbox there narrows to that one. Several
inboxes, chosen in Filters or the mobile drawer, show as `N inboxes` and are
restored as a set; an empty saved selection restores All inboxes. Once linked
accounts load successfully, a selected inbox that no longer exists resets to All
inboxes. This runs for the whole email view, including on touch devices before
the filter drawer opens. New email uses the originating email-view split even if another split
is active. Verify that
sidebar and menu selection stay in sync and that clearing preserves the current tab and other filters.
Sidebar rows, `New`, and the panel's back, forward and close controls act on primary-button
mousedown, so the selection changes before the click completes; a normal click
still works. Tags are available in the filter controls, not the sidebar.
Rows have trailing selection checkmarks; Close filters dismisses the sheet
without resetting its selections.

## Checklist email bodies

Send a body containing both checked and unchecked items, including a checklist
after an introductory paragraph and a nested checklist. Recipients should see
☑ and ☐ in the HTML and plain-text parts. Check both a confirmed agent send and
an email review card. Reopen a saved draft and reload a review card: the editor
should keep the original checked states and text, and sending it again should
produce one marker per item. Copying a checklist from the editor keeps the
ordinary clipboard export.

## Email reminders

Email's **Reminders** tab contains original conversations with active snoozes,
ordered by return time. Each row's clock opens the shared reminder command menu;
see [collection verification](reminders.md#email--reminders).

Use **H** on one selected email or its open conversation, **Remind me** in the
menu, or the header bell. These share the [email reminder menu](reminders.md#snooze-or-change-a-conversation).
A confirmed save archives the thread and advances within the invoking list.
Cancel and failed saves keep the current email. H on a pending snooze edits it;
**Remove reminder** returns it to the inbox. Bare H in a reply or search field
remains ordinary typing.

### Cache initialization recovery

With the GraphQL draft queue enabled, block the cache WASM download until its
bootstrap retries fail. Compose text and verify it remains saved on this device
with a synchronization status and Retry. Restore network access and reconnect or
press Retry: the same composer and working copy must remain, and synchronization
must resume only after the preserved queue is readable. Repeat while another tab
holds the cache owner lock; recovery must never steal the lock or erase its queue.
Storage/schema failures that cannot prove preservation show recovery/update
instructions instead of repeatedly reopening potentially damaged storage.

Date-grouped email lists start directly with today's messages; Today is not shown as a leading group heading. Older date headings remain visible and ordering still uses the server's thread activity timestamp.

## Saved email views

With `enableEntityAppearance` enabled, a saved view's owner can choose **Change icon** from its sidebar or header actions. Desktop embeds the shared picker; touch uses its sheet. Verify immediate icon/color/emoji changes and Remove in the rows and breadcrumb, including with unsaved filters. Turn the flag off: appearance remains visible, editing disappears, and open pickers close. Nonowners never get the editing action.

A saved view is a named
`kind: "email"` definition in the shared saved-view store; opening it queries
live mail with the viewer's access. See `docs/design/saved-views.md`.

- **Create.** The sidebar **Saved views** `+` (or the empty state's Create view)
  opens the builder: name, a hint that agents can create saved views too,
  People (one chip picker listing
  companies first, CRM companies by name and then your contacts' domains by
  how many contacts use them, then people, your own address included; typing
  `example.com` offers the domain above the people at it. A typed address adds
  a person and a typed domain, `@domain` or website adds a domain, with Enter,
  a comma, or leaving the field), Match from (From/To/Cc/Bcc toggle buttons, at
  least one on), Subject contains, Tags (a chip picker over the same team and
  personal tags as Filters, shown when any exist; a tag the viewer can no
  longer see reads Unavailable tag and stays), Labels (a chip picker over the
  labels people made, by whole name as Filters' Labels group lists them, with
  each inbox's avatar when labels span several, shown when any exist; a label
  the viewer can no longer see reads Unavailable label and stays), and an
  **Advanced settings** toggle that
  reveals Importance, Read status, Done, Latest activity, Inboxes (with two or more
  linked), and **Has** (Starred, Calendar invite, PDFs, Images, Documents); it starts
  open when the view already sets one of them. Values within one
  condition are alternatives; conditions all apply. Once the filters on Signal,
  Noise, All, Archived, Favorites or Calendar differ from the tab's own (or an
  inbox is chosen), **Save view** left of Filters opens the builder prefilled,
  as in Tasks, and **Revert** beside it returns to the tab's own filters and
  every inbox; Sent, Drafts, Scheduled, Reminders, Shared and Focus can't be
  saved. Search text is never saved.
- **New drafts.** Each creation or duplication immediately selects a fresh draft
  at the end of Saved views. Saving keeps its position; discarding removes it.
  Closing the builder retains the draft and its name, sharing, and filters.
  Leaving a dirty new view, opening a thread, switching views, or closing its pane
  asks **Discard** or **Keep editing**. Clean drafts and existing saved views do not ask.
  Browser close and reload use the browser's native unsaved-changes warning.
- **Open.** The view opens on All with every condition in the Filters
  controls; the header shows its name and a
  `…` menu, and built-in tabs stop looking selected. Changing a filter shows
  **Save changes** (owner) and **Reset**. Choosing a tab, or Return to Email
  from an unavailable view, goes back to the tab and inboxes it was opened from.
  The URL carries `mail.savedView=<id>`; a view the viewer can't open shows
  the unavailable state, never all mail. Email views are private, so their
  menus have no Copy link.
- **Order and unread.** Desktop rows drag to reorder (a 4px move starts the
  drag, so a click still opens the view). On phones and tablets, tap a row's
  menu in the sidebar sheet and choose **Move up** or **Move down**. Each
  action appears when there's a view in that direction. The order is personal
  and follows the account. A dot marks a view whose first unread page has
  unread mail.
- **Touch.** Views are listed and managed in the sidebar sheet opened by
  **Show sidebar**; the list header has no saved-view pill. The filter drawer shows "Save these filters as a view" with Save view
  and Revert above its footer, and Save changes/Reset in the footer while a view
  is edited.

Check: create a view for a contact and a domain, open it, mark a
thread read and watch the dot, reorder two views and reload, then search inside
the view and confirm results stay within it.

Opening a row clears its unread state immediately; direct details mark read when
ready. See [reading items](notifications.md#reading-items) for failure, keyboard,
mobile, and email inbox checks.


# Navigation and App Structure

The native macOS app reserves 40 px above the app layout for the inset overlay
title bar's traffic-light controls. Drag this top strip to move the window, or
double-click it to toggle zoom. The loading shell uses the same inset; browser,
Windows, Linux, and mobile layouts do not add this space.

On macOS, Back and Forward arrows beside the traffic lights navigate the active
split's history. Each arrow is
disabled when its direction has no entry. Sidebar controls remain inside each
workspace. The top-right split icon opens the default page (see
[Sidebar](#sidebar-a11y-names-are-load-bearing)) in another split to the right
of the active split, even when it is already open, and is disabled when that
split has no room to divide. Its tooltip is “New split” and displays the
registered new-split shortcut (`\`). The icon before it, “New split below”
(`|`), opens the default page stacked below the active split.

## Desktop tabs (macOS and Linux)

The title bar's center holds browser-style tabs on macOS; on Linux the same
strip is its own row under the native title bar. Each tab is a whole split
layout. Tabs you have visited stay mounted in the background: switching back
is instant and keeps scroll, selection, and editor state, each split keeps
its back/forward history, and stacked splits come back stacked at the sizes
they had. Background tabs are hidden, inert, and skip
rendering; past five, the least recently used unmount and reload when next
opened. Closing the active tab runs its unsaved-changes guards. A tab holding more than one split shows a
split icon with the count. The strip's `+` button (and `Cmd+T`) opens a tab on
the default page; the `X` or a middle click closes one (the last tab cannot close).
`Cmd+W` (File > Close Tab) closes the active tab, or the window when it is
the only tab, as in a browser; `Shift+Cmd+W` also closes the active tab but
never the window. `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle, as do
`Opt+Cmd+→` / `Opt+Cmd+←`, also from text fields and editors;
`Cmd+1`–`Cmd+8` jump to that tab and `Cmd+9` to the last. The AI and PSD editors
keep their own `Cmd+1` and `Cmd+7` while they have focus. On Linux, Ctrl
replaces Cmd (`Ctrl+Alt+←/→` for the arrows, which some window managers keep
for workspaces); `Ctrl+W` closes the active tab but never the window, since
there is no app menu, and does nothing with one tab.
Labels truncate at about 288px.
Cmd+click (Ctrl elsewhere) on anything that navigates opens the destination in
a background tab; adding Shift also switches to it. Every menu that offers
**Open in new split** (sidebar and favorite rows, list row actions, Chat rail,
project rows, Reviews) also offers **Open in new tab**, which opens the item in
a new tab and switches to it; in Cmd+K, `Cmd+Enter` does the same for the
selected item. Tabs are not draggable.
Tabs persist per user and restore on launch. Call pages (`/app/meet/...`) keep
the strip although they hide the rest of the app chrome; switching tabs there
leaves the call running in the background. In the browser and on Windows
the strip does not render.

The same entity can be open in several tabs. Selecting or opening something a
background tab shows opens it in the current tab, with no toast and no switch,
and each tab keeps its own instance, scroll, and history. Within one tab an
entity still has one split: opening it again focuses that split, while
Cmd+click or **Open in new tab** on it opens another instance in a new tab.

Deleting a project, document, task, or agent conversation removes it from Back
and Forward in parked tabs as well as the active tab. A parked split currently
showing the deleted item returns to its preceding page, or its list when nothing
came before it; it stays in its tab. The active tab and its focus stay
unchanged. Browser Back and Forward also skip the deleted item.

Reference captures (browser fixture with the desktop gates forced):
[a three-split tab beside a second tab](media/desktop-tabs/three-split-tab.png)
and [tabs restored after a reload](media/desktop-tabs/restored-tabs.png).

After native bundle updates, verify that Home and channel details load without
an update toast on every launch. Relative bundled assets such as Loro's WASM
must load through the webview, not native HTTP. A `vite:preloadError` with
`scheme tauri not supported` indicates an asset-routing failure; reloading the
same bundle does not resolve it.

A `vite:preloadError` (a lazy chunk or its CSS failed, usually after a deploy)
reloads the tab right away, once per build per tab session, when it is online,
holds no call or upload, and has no text being typed. Otherwise, and on a second
failure in the same build, the rail's update button (a toast on touch layouts)
offers the reload; the offer reloads a hidden tab by itself only if that build's
one automatic reload is unspent. A failed route chunk can still end on the
root error screen, which hides the offer.
The sidebar update button and its automatically opened popover are desktop-only,
even when the sidebar is shown on a touch device.

## External links in the native app

Desktop external links open in the system browser, whether activated by a normal
anchor, a `target="_blank"` anchor, or `window.open(url)`. Native webview navigation
handles this, not a window-level DOM click listener. Each activation should open
exactly once, without replacing the app or creating another app window. Macro app
links (including same-origin popup links) route inside the existing SPA. Standalone
`.html` documents on trusted app origins, such as `/billing-lab.html`, instead open
in a native popup without replacing the app or emitting an SPA navigation event.

Verify the `owner/repo#number` footer link in a pull request's floating details
panel with both a click and keyboard activation. The panel stops click propagation;
that must not prevent the link from opening or dismiss the panel. Also verify a
prevented click does nothing. Browser-only URLs such as `about:blank`, `data:`,
`blob:` and `javascript:` must not launch an external handler. Web browser anchor
behavior is unchanged. iOS/Android retain their existing JS opener fallback because
Tauri's native popup callback is desktop-only.

## Macro links in agent replies

A plain click on a Macro `/app` link in an agent's reply, in its session
transcript or in a channel message the agent posted, opens the item in the app
the way the reply's mention chips do: a new split on desktop, in place on touch,
and reusing a split that already shows it. On the web this replaces the new
browser tab; the desktop app takes the same path. Links to other sites, links no
app route matches, and Cmd/Ctrl/Shift/Alt or middle clicks keep opening a
browser tab, and links in people's messages and prompts are unchanged. To
check, ask an agent for a link to a document (`https://<host>/app/md/<id>`) and
to `/app/tasks`, click each, and confirm a split opens with no new tab.

## Returning from another page

A browser back/forward-cache restore reconnects the GraphQL cache worker and
live subscriptions in place; it must not reload the app or discard in-memory
editor state. For lifecycle verification, navigate to another document and Back,
confirm `pageshow.persisted` is true (otherwise this was a fresh load), then check
that cached reads, live updates, and the existing editor still work. Runnable
queued mutations should resume promptly, without waiting for the old poll or
local retry timer; durable leases and server-retry deadlines still apply.
Switching tabs or navigating an in-app route is not a back/forward-cache restore.

Browser cache ownership prefers a visible tab. When the owner hides, its engine
cooperatively drains and closes storage; if every app tab is hidden, storage parks
without retiring their clients or reloading pages. Background cache work waits.
Returning to any tab opens the same database in a visible owner. A visible owner
is not moved just because another visible window gets focus. Reads can wait for
normal warmup; if foreground handoff/resume exceeds one second, ordinary queries
use network fallback while cache-only reads never forward. Writes and received
mutation confirmations wait for storage instead of being sent twice.

On return, queued commits should produce a coalesced cache refresh, not rebuild
every cache-driven view after each intermediate write. Open Calendar, switch to
an unrelated tab (or fully cover Chrome with another macOS app), let remote
updates arrive, then return and immediately click an event and change the date.
Check that input is handled and the final events appear without repeated chip
rebuilds. Repeat with several hidden Macro tabs. `graphql_cache.change_batch`
reports the number of hints combined; individual commits and mutation replies
remain separate. The backend-free parking regression verifies five queued commits
produce one visible-cache refresh, but real macOS occlusion and calendar input
still need this manual check.

Verify the all-hidden case without activating the former owner: no held physical
owner lock after parking, preserved generation/queue, and successful reads/writes
from a returning tab. Start a query while parked, resume storage from another
tab, and verify that the original query completes—not just a fresh query key.
Replacement must not strand an in-flight query when it invalidates its snapshot;
cache-only reads still never use the network. Also verify a pending HTTP response
settling after parking and multiple surviving clients. A drain that Safari has already suspended still
waits for that worker to resume; no deadline kills it or steals its lock. Lifecycle
telemetry uses `park-started`, `parked`, `unpark-started`, `unpark-completed`, and
`visibility-handoff-*` owner events.

Safari can also restart the SharedWorker when its creating tab closes, leaving
another tab's port alive but its coordinator registrations gone. The surviving
page must re-register without a reload or cache wipe. Open two tabs, close the
first, and verify that cached reads and live updates continue in the second.
Repeat through another handoff and while requests are pending. Interrupted
optimistic enqueues must not be sent twice. A `graphql_cache.owner` event with
`ownerEvent: coordinator-restarted` distinguishes this from engine replacement
or a BFCache restore. A coordinator that restarts again within a minute of
reconnecting is reconnected after 1 s, then twice as long each time up to 30 s
(a hidden page once it is shown), while the page reads from the network; if
the wait refused a cache write, its views then refetch as after an outage. `cache.restart_count`,
`cache.backoff_ms`, `cache.restart_reason` and `cache.uptime_ms` on the event
show such a loop.

Firefox can stop starting the SharedWorker under its name after the process of the
page that started it crashes. Open three tabs and crash the first
(`about:crashcontent`): the others must get their cache back without a reload, at
times through a coordinator under a new name (`ownerEvent: coordinator-renamed`).

Separately, leaving the creating page while its SharedWorker is still downloading
can fail the survivor before its first ready frame. In an isolated Safari fixture,
hold that download, connect a second page, and navigate the creator through a
normal link. Release the asset and verify the survivor initializes on its bounded
registration retries without a reload. Retries wait 100 ms and 200 ms; navigating
or disposing the survivor during either wait must stop further constructors.
Verify BFCache restoration starts fresh without resurrecting the canceled retry.
Use `graphql_cache.registration_retry` to inspect wait timing and cancellation;
preserve the scope, existing queue, and conservative storage-failure handling.
Do not inject this failure into a live account or mistake it for a repeated-ready
loop.

The same write-safety rule applies when an owner navigates away without restarting
the coordinator: a surviving tab's enqueue may be committed even if its reply was
lost. It must report an uncertain outcome, not retry or fall through to a second
API write. Verify this lost-reply case only with an isolated synthetic fixture,
not by injecting mutation failures into a dev or production account.

## iPhone Duo navigation

Entity headers (tasks, documents, and email) float 0.5rem below the safe-area
edge on touch, matching the list-view top gutter. The content inset includes
that gutter and the header height, including when Duo is folded.

With a native build containing `layout_plugin`, the mobile navigation dock
follows UIKit's preferred edge: a right-side vertical sidebar in the usual Duo
layouts, the outer edge in Split View, and the bottom when horizontal bars are
appropriate. Search stays horizontal above the keyboard. More retains hidden
destinations, Settings, and dock customization; opening or closing the phone
must retain the current view and navigation order.

The vertical dock must share the outer system column beneath the status controls,
using UIKit's bar layout region. Verify that there is one column, with no second
dock or extra blank strip to its left; the content safe-area inset alone is not
a bar placement guide.

Verify closed/open, both rotations, partial folds, and both Split View sides.
Check Search focus, More, and a composer with the software keyboard showing.
Rotate and fold with search focused, including after switching to a hardware
keyboard: search must track the new viewport instead of retaining the old height.
Controls and content must clear each safe-area edge independently. Repeat on
a conventional iPhone; old native binaries retain the existing bottom dock.

## Android system navigation and sharing

In the Android app, Back first hides the keyboard, then dismisses the active
menu/drawer, then offers the press to the active view, then returns through
mobile pane history. Root Back backgrounds the app. A view that claims Back gets
it before history: in the mobile new-email composer, Back on an edited draft
opens **Draft options** with **Delete Draft** and **Save Draft** rather than
leaving, exactly as the pane's back button does; the full-screen reply saves
its draft and closes, as its back button does. Check that a canceled predictive Back
gesture leaves the current screen and draft untouched. After changing orientation or window size, focused inputs and
sheet actions should stay above the keyboard without an extra blank keyboard-sized
gap. Font-size and display-size changes should retain the active draft and update
safe areas. Also change display size with the keyboard hidden: bottom composers
must remain visible before the keyboard is opened again. Editors expose labeled
multiline textboxes for TalkBack.

On native phones, opening Tasks from a project's Overview pushes an internal
route step. The header caret and Android Back pop that step to Overview
without closing the project pane, even when it is the only pane. An edge swipe
pops the same step without previewing an unrelated pane. The next Back keeps
the usual pane-stack behavior. Tasks entries without a preceding Overview,
nested task routes, different-project history, and tablets retain their
existing behavior.

With the keyboard closed, the Android dock sits above the measured system
navigation inset with the usual 12px gutter. Check both gesture and three-button
navigation, including after rotation and display-size changes. Opening the
keyboard leaves only the usual gutter above it. With a bottom dock, iOS retains its 28px minimum bottom padding with the keyboard
closed (or its larger safe-area inset). With side navigation, composers use a
12px minimum bottom gutter instead; the keyboard-open gutter remains 12px.

Sharing text, links, images, or documents from another Android app opens Share to
Macro after login. A second incoming share waits behind the current one. Back or
outside dismissal asks **Discard this share?**; **Keep editing** preserves the
message and attachments. Failed uploads show **Retry** and block Send until they
succeed. Send stays disabled while posting and after success, including when
native queue cleanup fails; retrying cleanup must not post the message again.
Test rapid repeated taps with delayed cleanup and retry after a failed send.
On Android and iOS, if a send finishes after its sheet is canceled, cleanup must
leave any newer share pending with its attachments intact.
**Cancel** explicitly discards the current share. Send
is a real channel/DM mutation: do not use it in verification without authorization.
Android attachment controls open the system picker. File downloads open Android's
Save dialog; image share actions open its share chooser. Canceling either should
return to the existing editor without changing its draft. Large exports show
preparation progress and **Cancel**; a canceled save must not report success.

The native share sheet is shared with iOS. When testing iOS email attachments,
paste an image and select one from Photos: plugins without a native checksum
must hash the staged image bytes, retain the real attachment size, and upload
successfully rather than hashing the empty JavaScript placeholder.

## Direct URLs (all under the frontend origin)

| Route | Surface |
| --- | --- |
| `/app` | Redirects to the default page (the first visible app in the sidebar, Home unless the person reordered or hid apps); on touch, an authenticated visit goes to `/app/notifications` |
| `/app/welcome` | Login page (when unauthenticated) |
| `/app/invite?token=<token>` | GTM invite welcome page ("Welcome, <first name>", Continue → signup). Links come from the staff portal, last 48h, and grant the first month of Premium free once the account is created |
| `/app/internal/invite-links` | Macro staff only (`@macro.com`): create GTM invite links and track opens, signups, and subscriptions |
| `/app/internal/status` | Macro staff only (`@macro.com`): set the system status (Operational, Degraded, Major outage + message), see its history and the `POST /auth/system-status` API. A non-operational status shows a banner across the top of the app for every user; open apps update over the connection gateway. Its close button hides that alert on this device, across reloads, remembered by the alert's id in localStorage; a new alert shows again and clears the stored id |
| `/app/home` | Home (notifications + recent activity); the default page on desktop while it is the first visible app in the sidebar |
| `/app/home/<block-type>/<uuid>` | Home with an item opened inline; `<block-type>` may be an alias such as `task`; a targeted channel message uses `sN.channels.messageId` (and optionally `sN.channels.threadId`) and a document comment `sN.drive.commentId`; a calendar row renders the Calendar view inline at `/app/home/calendar/<month-or-week-or-day>` with the event, occurrence, and locator range in `sN.calendar.*` |
| `/app/mail` | Email client |
| `/app/mail/<uuid>` | Email with a thread opened inline; a targeted message uses `sN.email-detail.messageId` |
| `/app/channels` | Channels list |
| `/app/channels/<uuid>` | Channels with a conversation opened inline; message/thread targets use `sN.channels.messageId` and `sN.channels.threadId`, in the same namespace as the Channels tab |
| `/app/drive` | Files (Drive defaults to My Files) |
| `/app/drive/<recent-or-shared>` | A Drive tab (`/app/drive/tab/<...>` remains a compatibility alias) |
| `/app/drive/folder/<uuid>` | A Drive folder; breadcrumbs resolve from current accessible folder data |
| `/app/drive/<document-type>/<uuid>` | An item opened inline in My Files |
| `/app/drive/folder/<uuid>/<document-type>/<uuid>` | An item opened inline in its Drive folder; document types include `md`, `task`, `skill`, `snippet`, `canvas`, `pdf`, `code`, `csv`, `image`, `video`, `spreadsheet`, and `unknown`. Databases and forms opened from Drive use `database` and `form` |
| `/app/tasks` | Tasks table |
| `/app/tasks/<uuid>` | Tasks with a task document opened inline |
| `/app/agents` | AI chats / agents list |
| `/app/agents/archive` | Archived conversations; direct links and reloads preserve the archive route, and Back/Forward return between it and the Agents list |
| `/app/tasks/projects` | Projects collection inside Tasks |
| `/app/tasks/projects/<uuid>/overview` | Project detail in Tasks, with breadcrumbs, properties, description, and discussions; replace `overview` with `tasks` for the task list |
| `/app/component/project-compose` | Native project composer, sharing the task composer layout and property controls |
| `/app/component/new-project` | Alias for the project composer; existing links remain valid |
| `/app/initiative/<uuid>` | Shared project link; opens the project in Tasks |
| `/app/component/initiative-view~<uuid>~overview` | Compatibility link that opens the project in Tasks |
| `/app/agents/<uuid>` | Chat agent session with the Agents sidebar |
| `/app/screen/<harnessId>` | An agent teammate's computer screen: watch, and take over as an owner or admin ([agent-screen.md](agent-screen.md)) |
| `/app/coders/<uuid>` | Code session with the Agents sidebar |
| `/app/agents/dm/<channel uuid>` | An agent teammate's DM beside the Agents sidebar (desktop); in a narrow pane redirects to the channel |
| `/app/agents/chat/<uuid>` | Legacy AI chat opened in the Agents workspace (`/app/agent-chats/<uuid>` remains a compatibility alias) |
| `/app/calls` | Calls list |
| `/app/companies` | Customers (CRM; needs a team). The selected list is `sN.crm.tab` |
| `/app/companies/<company-or-contact>/<uuid>` | Customers with a company or contact opened inline, keeping its list's `sN.crm.tab`; a record tab other than Overview adds `/<team-emails-files-tasks-projects-or-calls>`. On desktop, `/app/company/<uuid>` and `/app/contact/<uuid>` redirect here, a `comment_id` moving to `sN.crm-record.commentId`; touch devices keep those standalone pages. A person's email or a company's `@domain` in place of the uuid, here or on those pages, is looked up and replaced by the record's id; with no match a toast says why and the link opens nothing (a page loaded from it shows the record's load error) |
| `/app/companies/pipeline/<uuid>` | Customers on a pipeline; `/<company-or-contact>/<uuid>` after it opens a record from the pipeline. `/app/pipeline/<uuid>` redirects here |
| `/app/companies/<company-or-contact>/<uuid>/<tasks-emails-or-calls>/<item-id>` | Customers with an item the tab lists (a task on Tasks, a thread on Emails, a call on Calls) selected inline; the section determines its type, with no redundant typed URL fallback. The same suffix works under a pipeline. Workspace activity keeps the item's type metadata (`/app/companies/<item-type>/<item-id>`), and any other record item keeps it after the tab it was opened from: Overview notes and Recent emails threads (`/company/<uuid>/email/<thread-id>`), Files, and a reference in the details on a tab that doesn't list its type (`/company/<uuid>/team/document/<id>/md/task`) |
| `/app/activity` | Activity heatmap + feed |
| `/app/for-you` | For you: the person’s suggestions in lists, Today, To do, Suggestions (work Macro can do) and Done, chosen in its sidebar (`sN.forYou.view`), or one section’s rows (`sN.forYou.topic=<key>`, which replaces the list; one that groups nothing shows Today) (`enable-suggestions`, desktop only); redirects to Home when the flag is off or on touch. `sN.forYou.suggestion=<id>` scrolls to that suggestion |
| `/app/notifications` | Unified Notifications view |
| `/app/notifications/calendar/<month-or-week-or-day>` | Notifications with a calendar notification's event open in the Calendar beside the list; the event uses `sN.calendar.*` |
| `/app/calendar/<month-or-week-or-day>` | Calendar; the focused event, its occurrence, and the locator range use `sN.calendar.*` |
| `/app/calendar` | Redirects to `/app/calendar/<month-or-week-or-day>` at the remembered period (Day on phones and Week on desktop by default), keeping an `eventId` |
| `/app/scheduling` | Scheduling workspace: booking links, availability, bookings, insights, and booking page |
| `/app/external` | External: link a personal WhatsApp account and adopt independently shared WhatsApp groups (requires the `enable-whatsapp-linked` flag; see [External](external.md)) |
| `/app/<document-type>/<uuid>` | Legacy document URL (including `md`, `pdf`, `canvas`, `spreadsheet`, and the other Drive document types); redirects to `/app/drive/<document-type>/<uuid>` |
| `/app/database/<uuid>` | A database with table and board views (requires the Databases flag). Links and opens outside Drive stay at this URL; opened from Drive, it shows inline at `/app/drive/database/<uuid>`. `?tableId=…&viewId=…` opens that table and view; `&rowId=…` also shows that row |
| `/app/documents`, `/app/files` | Legacy Files views; redirect to `/app/drive` |
| `/app/chat/<uuid>` | A standalone AI chat |
| `/app/routines` | Routines list in the Agents workspace |
| `/app/routines/new` | A new routine's page, saved only by **Create routine** |
| `/app/routines/<uuid>` | Routine settings, triggers, and run history in the Agents workspace |
| `/app/agent/<uuid>` | An agent session (opened from `@macro`, `@coder` or `@cursor`) |
| `/app/md/<doc>/chat/<chat>` | Doc + doc-scoped chat in a split |
| `/app/md/<doc>/channel/<channel>` | Doc + channel in a split |
| `/app/settings/account` | Settings (also `/app/settings/api-keys`, `/mcp-server`, `/shortcuts`, etc.) |
| `/app/debug/ui?ui=invert-util` | UI gallery, including the inverted Markdown demo on the InvertUtil page |
| `/app/debug/create-menu-demo` | Inline create-menu comparison: classic list, minimal carousel, and details on the left. Each has independent search and selection; choosing an item only updates the preview status and creates no data. |
| `/app/debug/data` | Contact snapshot inspector: search or browse one 50-row window, Next page replaces rather than appends, and Restart fetches from the server. Empty server pages can still have a continuation; offline/partial cache results are not authoritative absence. JSON export includes only the visible window. |
| `/app/debug/<component>` | Registered debug views (for example `icon-gallery`, `md`, or `agent-ui`); existing environment gates apply. `/app/component/<component>` remains a compatibility alias for these views |

Each `~`-separated part of an app URL is a split (`/app/home/~/drive`). The
pages outside the app (`/app/login`, `/app/welcome`, `/app/signup`,
`/app/signup/agent`, `/app/agent-setup`,
`/app/onboarding`, `/app/setup`, the invite pages, `/app/meet/...` and
`/app/task-slug/...`) render without the split layout and take one part only.
`/app/login/~/home` and URLs nothing matches, such as `/app/garbage`, are
replaced with `/app`, which goes to the default page or to login. An unknown split among app
splits (`/app/mail/~/garbage`) shows the in-split 404 instead. A split that
navigates to a page outside the app replaces every split; Back restores them.

Search-result locations use pane-local namespaces: `channels` (message/thread),
`email-detail` (message), `markdown-detail` (node), `pdf-detail` (page and highlight
context), `word-detail` (a Word document's paragraph and the term the find bar
shows), `agent-detail` (turn/author), and `call-detail` (transcript segment).
A `seek` value identifies each click so selecting the same hit again scrolls again.
Markdown, PDF and Word targets also name their document so navigation to another file in
the same workspace cannot apply the previous file's target.
Channel-message @mentions and AI-generated channel mentions also preserve their
message/thread target when opening a channel or reusing its existing pane.
Returning to Home's list clears the prior target, so reopening an item without
a specific location does not replay the previous search hit.

Email snooze notifications and copied links target the original email
conversation. The **Reminders** collection is a tab inside Email; standalone
reminder routes and the former Home reminder detail route are removed.

When an event opens inline from Home, changing the Calendar period stays under
`/app/home/calendar/`, updates the period segment, and re-focuses that event.
Back/Forward restores the period and its event locator from `sN.calendar.*`.
While Home's own calendar is open, a Home calendar row (a reminder, a join
request, or any event) re-aims it in place, even when Calendar is also open in
another split, as Home's preview does for a document it already shows. When
Home shows its list or another item and Calendar is open in another split, the
row retargets that split instead: a click or Enter also focuses it, and
arrow-key browsing moves it without taking focus from the list. Shift-click
keeps reusing that split, as the notifications panel does.

Home uses the shared channel and file details for channel conversations and
supported documents, with a **Home** breadcrumb that returns to the list. A
channel message or thread target stays in its conversation. Document comment
targets, spreadsheets, unknown items, and other unsupported block types retain
the legacy inline preview so their navigation still works. The URL shape stays
`/app/home/<block-type>/<uuid>` in either rendering mode.

Desktop Home names a document comment event only when it is the latest
outstanding notification and is at least as recent as the activity that placed
the row there. Newer own activity, or an event without a supported comment
description, shows the document/task title and opens the entity without a
comment target. Older notifications retain their unread state and remain
available to notification actions.

On touch devices, documents (including tasks) open in legacy blocks rather than
inline Drive details. Canonical `/app/drive/.../<document-type>/<uuid>` links also
fall back to legacy document routes. This uses touch detection, not the native-app
check: in DevTools, enable touch emulation rather than only narrowing the viewport.
Legacy document URLs upgrade to Drive only when desktop detail rendering is enabled.

The outer navigation rail uses 20px icons in 40px buttons with 4px gaps.
Command and create-menu headers have 20px horizontal and 12px vertical padding.

Splits: the app is a tiling window manager. Active light-theme panes are white;
inactive desktop panes are slightly darker than the active pane across themes,
while retaining the theme hue. Any split can be divided beside or stacked:
the split menu (right-click a split's header) offers **New split left**,
**right**, **above**, and **below**, each splitting that split and disabled
when it lacks room (400px wide, 240px tall per split). `\` (or Cmd+\ while
typing) opens the default page to the right of the active split, so in a
stack only the active split divides; `|` (Shift+\, or Shift+Cmd+\ while
typing) stacks it below. The split menu's new splits open the default page too. A new split beside others along the same axis takes an equal share.
Option+Shift-click (Alt+Shift elsewhere) on anything that
Shift-clicks into a new split opens it below the split it came from. Closing a
stacked split gives its space to its neighbours; **Swap split left/right**
trades places with the previous or next split in reading order, and the tiles
keep their sizes. Public variable-length routes use
`~` as the boundary between panes
(`/app/drive/folder/<uuid>/~/mail`). Panes are listed top to bottom, left to
right, and a `layout` key records stacking when there is any:
`/app/home/~/drive/~/mail?layout=r2pc2pp` is Home beside Drive over Mail
(`p` a pane, `r<n>` side by side, `c<n>` stacked). Without the key the panes
sit side by side; sizes are not in the URL. Legacy fixed `type/id`
pane routes remain accepted. Known app-view URLs under `/app/component/` redirect
to their canonical paths above; legacy composers keep their existing paths. Split-specific view state uses positionally
namespaced query parameters such as `s0.drive.sort=created_at`. Route identity
and breadcrumb nesting remain in the path. Home, Email, Tasks, Channels, and
Customers store the selected tab under `sN.home.tab`, `sN.mail.tab`,
`sN.tasks.tab`, `sN.channels.tab`, and `sN.crm.tab`. Customers uses `people`,
`list:<uuid>`, or `hidden`; a pipeline is a path instead. Companies is the
default and omits the key. Omitted tab keys mean each view's default. Mobile Channels always opens its
Recent conversation feed and ignores legacy mobile-tab selections.
Changing tabs updates the URL, and browser Back and Forward restore the
selection independently in each pane. Inline detail links preserve these keys.
Desktop panes expose Close when available and omit split-history back/forward
buttons. Mobile content panes retain their back button; Scheduling omits it in
favor of its owner and view-navigation islands, except while creating or editing
a schedule: a separate **Back to availability** pill sits beside the editor
title, matching other mobile routes.

Projects are available without a feature flag.
Projects live within Tasks. Open **Show sidebar** on touch to choose a built-in
project view or a saved project view. The Tasks dock button remains selected;
Projects has no separate dock/More entry, header tabs, or saved-view picker.
Saved project views follow the built-in project views; **Create view** is the
last item. Hold a saved-view row on touch for its options sheet; desktop keeps
the hover More menu. Collection headers keep navigation left and search/filters right.
Project definitions use the `sN.projects.savedView` search parameter; opening a
project pushes detail and Back returns to that collection.
Existing Files folders stay separate from task projects.

Projects open as native detail views within Tasks, preserving its sidebar and
shared breadcrumb navigation. The Projects breadcrumb returns to the same list,
filters, groups, and scroll position. Opening a task from a project extends the
trail so the project remains a return destination. The standard side-panel
toggle shows project properties. Their URLs preserve the selected section on reload;
discussion links append `~<message-uuid>` to the project's `overview` route.
Existing `activity` routes open Overview, preserving a target message when present.
Cmd+K includes a Projects category, projects matching a typed All query, and
`New project`. Projects come from Quick Access like documents and channels:
the GraphQL cache backfills them in its `initiatives` lane and indexes them for
local search, so typing never waits on a request and rows stay in place. Cmd+K
finds only projects the cache or the Quick Access feed has loaded. When the
cache has not answered a typed Cmd+K search within two seconds, or has failed
it (a cache that is starting, busy, or changing owner across tabs), Cmd+K and
phone Search's name list also ask the search service for names matching the
text (`useCommandServiceSearch`, `search_on: name`), once typing pauses for
`SERVICE_SEARCH_DEBOUNCE_MS` as Search does, and list them among the rows,
shown as the cache's rows are (no highlighted name), until the query is
cleared; a late cache answer still joins them. A picked
category narrows the request with its `type:` names before the service's page
limit (All asks for every kind; People and Projects don't ask), and nothing is
asked with the search service off or for text it doesn't search (quotes alone). Selecting a
project opens its overview; Shift-selection opens a new split. The global Create menu also offers `Project` (C, then P with search mode off), including
the full mobile Create sheet. Project opens the same popover host as task creation: a dialog
on desktop and a bottom drawer on touch. It keeps focus in the project-name
input, and `Continue editing in split` transfers the current draft. Existing
folders remain available in Files search.

Touch collection filters and the top fade are bounded to their list pane, leaving
sidebar titles and collapse controls clear. Tasks, Drive, Email, and CRM keep the
list viewport full height: the measured filter inset is inside the scroller, so
rows start below the controls and scroll behind them. Drive folder paths and
stacked CRM activity controls contribute to that measured inset.

The app views are referred to as **workspaces**. Desktop navigation sidebars
start at 256px and dock above the shared 720px container breakpoint, overlaying
at narrower widths. A new split shows its sidebar like any other; hiding it
there lasts for that split, across the views it shows, and leaves the first
split's saved choice alone. At 720px or narrower, desktop Chat and
Notifications fill the split with their list until a row opens, which then
fills it with **Back** returning to the list. On wide touch, list-aside views (Chat, Agents, Notifications)
keep their list on the left and open selections in the right preview. Their
initial list width is 403px, with thin desktop-style pane dividers.

Mail, Drive, Tasks, CRM, Calls, and Reviews instead keep their main list on the
left and reserve an empty preview on the right until selection. Their outer
sub-view navigation takes no column: **Show sidebar**, first in the list's
filter row, opens a sheet from the left over that list pane. The preview stays
in place to its right. Picking a destination closes the sheet; closing
it restores focus to that button. Opening or closing it preserves the list's
scroll, the selected detail, and its draft. Its temporary visibility does not
change the saved desktop sidebar preference. Resizing a hosted detail preserves
its mounted editor; existing narrow-touch standalone route transitions still
apply. Ordinary wide-touch selections stay inline; modifier actions retain
new-split behavior.

At 720px or narrower, touch navigation keeps its existing single-pane behavior.
Chat shows its full-frame conversation feed without a sidebar or expand button;
Notifications fills its pane and opens items as standalone pages. Home's composer
is desktop-only. The app shell and Duo navigation strip use the same panel
background as the surrounding views. Workspace navigation uses shared 32px rows (44px on touch), 16px
glyphs in aligned 20px icon slots, a 6px text gap, and compact sentence-case section
headings. Tags and folders have a separate disclosure button on the **right** of
the row: clicking the label selects the destination; clicking Expand/Collapse
only opens or closes its children. Selecting a Drive folder or tab closes an
inline detail into that destination; it does not navigate back to Drive's root.
Drive's **New** menu (in the sidebar and after the header's Sort and Filter
buttons; beside the title in narrow layouts) is headed
**Create in &lt;folder&gt;** and creates everything in the open folder; on a tab or
the Drive root it reads **Create in Drive**. **Folder** opens a **New folder**
dialog with `Untitled folder` preselected; creating keeps Drive where it is and adds
the folder to the open folder's list. Creation and completed folder uploads show
a compact toast with a success check, a folder icon beside **&lt;folder name&gt;
created/uploaded**, and **Open**, without a separate description.
Failed folder submissions retain separate **Retry** actions on desktop, even when
their failure titles match; each action restores its own unfinished draft.
Every other item opens as an inline detail in the open folder or tab once created
(`/app/drive/folder/<uuid>/spreadsheet/<uuid>`, `/app/drive/database/<uuid>`),
the same as opening an existing file: the Drive sidebar stays mounted and no
loading pane replaces Drive. Databases and forms opened from Drive's list or
favorites show inline the same way. **Database** and **Form** are offered only
outside folders.
Home, Email, Tasks, Channels, and Drive keep their workspace provider mounted
while typed child routes own the accepted inline detail. Tasks and Email replace
the list with detail, capturing its focus and scroll state before disposal. Their child
selection participates in browser Back/Forward independently per pane. Explicit
return controls navigate to the workspace's list root. Multiple panes navigate
their child routes and history independently; returning to a list does not
activate another pane. Opening a resource already displayed in another pane
activates its owner through router claim arbitration, preserves the owner's route,
and applies compatible search targets to that pane. The compatibility preview
guard can instead reject a conflicting embedded preview. On touch, Home, Email,
Tasks, and Channels detail URLs fall back to the existing full-block surface.
Legacy email
and channel message targets are normalized into per-pane search by ingress
middleware, including external/history navigation; explicit namespaced values win.
Unavailable documents retain their error/retry UI rather than navigating away.
Long destination names are single-line and
expose the full name on hover. Section chevrons point right and stay visible when
collapsed. Expanded chevrons point down and appear when hovering their section;
the section heading also brightens on hover. Sections and nested branches briefly
animate height and opacity when toggled, and respect reduced-motion preferences.
The sidebar spacing contract uses 8px outer gutters, 24px between sections, and
4px between a section header and its rows. Leading icons and trailing actions
share rails 26px from either edge, including collapse, search, add, and tree
controls. Use the shared slots described in
[the sidebar spacing guide](../../apps/web/src/components/view-shell/README.md).

### Reorder workspace sidebar sections

On desktop, drag a section heading past another section to change their shared
order. An eight-pixel mouse movement starts the drag; a click still collapses the
section, and header actions still run normally. Tab to a headed section's
**Reorder** control and press Up or Down for keyboard reordering. This works in Email,
Drive, Tasks (including Projects), Customers, Calls, Reviews, Agents, Calendar,
Passwords, and Settings. Chat uses the same interaction with its existing
section preferences.

Reload to verify persistence. Each account and workspace has its own local
order; moving Email sections does not move Drive sections. New sections retain
their default slot, and removed sections are ignored. Unnamed navigation groups
and the mini calendar share that order but have no grip, drag behavior, or keyboard
move control. Drop a headed section before or after them to change their relative
positions. Account and workspace selectors, search/create controls, promotions,
and footer tools stay pinned; they have no drag handle or drop target. Old saved
keys cannot move them.
At 390×844 with touch emulation, headings still collapse and actions still work;
section dragging and the keyboard reorder control are desktop-only.

Desktop app navigation panels have **Hide navigation** at the right end of their
48px title bar. It hides only that split's navigation; **Show navigation** (the
hamburger) appears before the main header's title/breadcrumbs, including when a
document, email, or conversation is open. Home's filter sits in the right group,
before search and **Hide navigation**.
A desktop view's name opens the view switcher: clicking it shows the rail's apps
in rail order, then the More apps, with a check on the current one. Choosing one
replaces the view in that split, not the active split; Shift opens it in a new
split. A view another split already shows (Notifications, Agents, Customers)
opens in this split too, leaving the other split as it is; only Calendar brings
up the split already showing it. The keyboard lands in the split the choice
opened in, so its list keys (`j`/`k`, arrows, tabs) work without a click.
The navigation panel's title shows the name with a caret, sharing one
hover background. Short names stay whole; long names ellipsize without shrinking
the caret. Saved-view icons stay beside their labels on one line. List headers
reserve the title's natural width and scroll the controls beside it when space
runs out; the switcher trigger stays inside the header's clipping boundary.
Main headers show the name alone, with the same hover: `ViewSidebar.Title caret={false}` for
plain titles, and the first breadcrumb
(Drive, Email, Tasks, Reviews) while it is the current page; deeper, that crumb
returns to the list. Titles that name content rather than the view (Calendar's
date, a channel, an agent session, a CRM record) do not switch views. Touch
devices show plain names and keep the dock.
The split's **Close** control aligns with the navigation icons when expanded and
appears immediately before the hamburger when collapsed. Both use 16px icons in
24px desktop buttons. Close remains hidden when the split cannot be closed.
The hamburger sits directly beside the item title or view breadcrumbs. Narrow
desktop Drive headers use a plain view title; use the hamburger to navigate.
**Cmd+.** (Ctrl+. on Windows/Linux) toggles navigation in the active split, even
while typing. It leaves the outer app rail and other splits in place. Docked
navigation and the adjacent content animate their width over 140ms, with a brief
sidebar fade; reduced-motion preferences skip the animation.
Narrow navigation overlays use the same brief width and opacity animation.
Visibility is a sticky preference per app type (Home, Email, Chat, Tasks, Drive,
Agents, Customers), independent of other apps and restored on reload. Narrow
workspaces reopen navigation as an overlay; the backdrop or **Hide navigation**
closes it temporarily. Opening or closing the narrow overlay never changes the
saved wide-layout preference. Widening restores that preference, including in
Home and Chat: navigation returns unless explicitly hidden at desktop width.
Shrinking again starts with the overlay closed. Chat is the exception while no
conversation is selected: its navigation stays docked with no **Hide
navigation** control. Views whose sidebar is their list (Chat, Notifications)
skip the overlay when narrow: the list fills the split until something opens,
which then fills it with **Back** in place of the hamburger (see
[Chat navigation rail](channels.md#chat-navigation-rail)).
Settings navigation always stays docked at desktop width with no **Hide
navigation** control; only its narrow overlay opens and closes.
The overlay never contains the split's **Close** button. Mobile keeps
its existing navigation controls. Block detail panels (including Calendar) have
**Hide side panel** in their own header and a hamburger **Show side panel** beside
the main title when hidden, with separate preferences per block type.

Desktop splits, including a single split in the browser or native app, appear as
individually bordered panels with 8px corners and 6px top, right, and bottom
insets and 6px resizable gaps between them, side by side and stacked. The
leftmost panels sit flush against the app rail, which has no right divider.
Touch layouts keep their existing presentation.

Split focus mode (`Shift+Esc`) floats the active split in a rounded, bordered
panel over the same glass scrim as dialogs. Click the scrim or use the shortcut
again to restore the split layout.

On desktop, when navigation replaces a pane's content, keyboard focus moves into the active
pane. If the destination editor or input focuses itself, it keeps focus. A
focused search or other input outside the panes remains focused while it is open,
unless an open from it lands on a split already showing the item, which then
takes focus (below).

Image lightboxes, channel media viewers, sharing, and onboarding dialogs use
the standard glass scrim. Scroll-edge indicators fade smoothly toward content
and disappear at the corresponding scroll boundary. Image and video error
placeholders retain diagonal stripes.

Shift-click on content links requests a new split wherever splits are supported,
including mentions, references, folder links, and list rows with a linked preview.
The new split stays active with the keyboard: the split focus tracker lets only
focus the person moves claim activation, a focus change more than 90 ms after the
latest activation that follows a press or key after it. So the press's own focus
in the list, however late it is handled, and a list putting focus back on its row
as it re-renders, don't take activation back. Focus that lands on an iframe
(whose press only the iframe hears), or that follows the active split's close,
still claims it (`tests/splitFocusTracker-order.test.ts`).
A plain click in a split that isn't active makes it active, also when the open
replaces the clicked row, as Tasks and Mail lists do: the tracker remembers the
split a press lands in, and when focus then falls to the page within a second,
it activates that split unless another activation came after the press.
Unmodified clicks keep each surface’s default (same split, preview, or new split).
Existing-content deduplication and split-capacity limits still apply; touch devices
continue to navigate in place. When another split already shows the target, even
as a detail inside another view (a Customers record, a project under Tasks),
Shift-click brings that split forward instead of opening a second one
(`createNewSplit` activates the pane the router hands the open to;
`tests/claimed-replace.test.ts`); that pane is activated but does not take
keyboard focus. On desktop, a split the layout itself finds already showing the
target also takes keyboard focus, once the press that asked for it is over, so
its keys work and the list that was clicked doesn't keep a focus whose split is
no longer active (`tests/reuse-focus.test.tsx`). Touch devices only activate it.

A block mounted in an inline detail is reused when opened elsewhere. Mentions
and notifications activate its host without a toast; explicit list or Cmd+K
selection shows `Content already open` to explain the move. Duplicate
mounts reached through direct layout paths show the same message instead of a
second block instance.

Desktop inline content previews use a 48px header with a muted bottom divider,
aligned with the adjacent sidebar title bar (such as Home). Standalone block
headers use the same height without a bottom divider. Preview headers and toolbars
are transparent so they blend with the pane's inactive background. Header controls
stay centered and the preview body fills the remaining height below the divider.

## Sidebar (a11y names are load-bearing)

The outer sidebar is an icon rail; labels appear in tooltips.

Open **More → Customize sidebar** to show, hide, or reorder available apps.
On desktop, drag an app by its **Reorder <name>** handle; Up/Down on the focused
handle also moves it. Touch devices offer move buttons. Home moves and hides like
any other app; a hidden Home stays in More, and `g h` and `/app/home` still open
it. The top app shown on the rail is the default page: `/app` (launch, sign-in,
invites), a new desktop tab, the new-split controls, finishing onboarding, and
closing Settings when nothing came before it all open it. Home is the default
page until the person changes the order, and again when every app is hidden. A
flag that has not loaded yet counts as on. The preferences live in this
browser's storage (`macro:sidebar:prefs`) and do not sync. Touch devices use the
mobile dock: an authenticated visit to `/app` opens Notifications (`TOUCH_LAUNCH_ROUTE`), and the other default-page entries open Home. Verify that hovering within a destination row keeps the drag
preview stable, dropping saves the order, and reopening retains it. In short
desktop windows, the rail shows only whole app buttons: apps that don't fit move
to the top of More in rail order, and More and the footer remain reachable.
Touch devices retain the flag-gated Reviews tab in Tasks.
Scheduling appears in Customize sidebar only when the calendar-scheduling flag is
on. It starts hidden in More, including for existing sidebar preferences. Enable
its checkbox to place it on the rail, then reorder or hide it like other apps.
Showing Scheduling removes its duplicate from More; the choice survives reload.
Activity appears in Customize sidebar only when the `enable-activity-feed` flag
is on and, like Scheduling, starts hidden in More (also for existing preferences)
until enabled on the rail.
Notifications (bell, `g i`) follows Home in the default order and is shown on
the rail by default; Home answers `g h`. Its unread dot follows Home's unread dot.

External (plug icon, `g x`) appears on the rail only with the
`enable-whatsapp-linked` flag; it starts shown and can be hidden like other apps.

- Top: buttons `Create` and `Search`. Clicking `Search` (or `/`) opens and
  focuses global search with an empty query and no rows, or brings forward a
  split already showing Search as it is; Shift+click opens another empty one in
  a new split, including when Search is already active. The command menu stays
  on ⌘K (Ctrl+K elsewhere).
- Nav: `Home`, `Notifications`, `Drive`, `Email`, `Chat`, `Tasks`, `Calendar`,
  `Agents`, `Customers`. Customers is
  hidden only once CRM access is proven denied, including in More, customization,
  and the phone dock, and stays while that check is pending or has failed.
  Calendar shows a next-meeting badge (`Now`, or
  minutes under an hour away) unless **Next meeting countdown** is off in
  **Settings → Calendar**.
- Bottom: `Settings` (`Ctrl ;`) — a gear with the signed-in account's profile
  photo as a badge in its corner. It opens Settings directly in the active
  split (Shift-click for a new split); there is no account menu. Log out lives
  on **Settings → Account**, and the command menu is `Ctrl K`.

Above Settings, the question-mark **Help** button opens a menu: **Message
support** opens your support channel (hidden when you have none), **Book a call**
opens the booking page, and **Email** starts an email to support.

The rail highlights the workspace shown by the **active split**, not every app
named in the multi-split URL. Nested details keep their owning workspace selected
(for example, a thread under Email or a document under Home). Selection changes
when navigation commits; a pending preload or a refused leave guard does not
select a destination that is not shown. Pressing the current workspace while
an open item hides its list (a thread in Email, a conversation in a narrow
Chat split, a preview in a narrow Notifications split, a task, project, file,
record, review, call or password item that replaced its list) returns to that
list, as the item's Back does, keeping the list's tab and filters. Customers
closes Settings and any record at once. Where the list stays on
screen beside the item (wide Chat, Notifications and Email with the reading
pane, Home, Agents, External), or at the list, the press preserves the
workspace as it is; during a pending navigation, the same press cancels that
navigation without adding a duplicate history step. Pressing another
workspace still resumes its last item.
A later ordinary rail press also cancels a new split still preloading from the
active split's earlier Shift-press. Already-open splits and pending work from
other splits remain intact.

Ordinary rail, More-menu, and Go To shortcut navigation resumes opted-in apps'
last locations during the current session, including nested details, tabs,
filters, and local state registered with the split entry (such as scroll or
selection). A Go To shortcut that names a tab opens that tab
instead: `g e` lands on Email's Signal and `g s` on Sent, as do their command
menu entries. Views opt in with `useViewRestoration()`; views without the hook keep
ordinary navigation behavior. The mobile dock uses the same memory. Search
doesn't opt in, so it always starts a fresh search. Memory is account-scoped and clears on reload,
sign-out, or account changes. A leave guard stages each snapshot, but only a
committed navigation saves it; refusal, cancellation, failure, and supersession
leave the saved snapshot unchanged. Direct links and explicit Shift/open-in-split
actions keep their requested destination. Closing a detail before switching apps
remembers the list, not the closed detail. Views unmount normally; this is not a
keep-alive cache for editors or other transient UI.
On desktop, if the remembered detail is already open in another split or
its inline preview, switching apps opens the requested app's list in the target
split instead of moving focus to the existing detail. For example, with Home on
the left and a Chat conversation on the right, select the left split and press
Chat: the left split shows the chat list and the right conversation stays open.
This applies in either direction across apps: with a task open on the left and
Home on the right, choosing Tasks from the right view switcher opens the task
list there and preserves the left task, its state, and its history.
See the [redacted desktop example](media/navigation/chat-list-left-split.png).
Verify Chat → open channel → Calendar → Chat restores the same channel, then
repeat with a filtered list and a nested Drive item. Check mobile dock switching,
split Back/Forward, refused leave guards, explicit links, and account changes.
Verify rapid app presses, returning to the currently shown app while another app
loads, split focus changes, closing a split, and split Back/Forward. The last
requested destination must win, and a later return to an earlier view must not
revive an old highlight.

Start a new AI chat from the Agents workspace; the rail has no separate
new-chat-in-a-new-split button. Its tooltips
use the standard 400 ms hover delay and 300 ms grace period between items.
Home, Notifications, Email, and Chat show a small accent dot from the
Notifications inbox's unread rows (see [Notifications](notifications.md)).
Cold offline launch must retain navigation even while badge queries are
pending, and never blank the app shell. Verify both unreachable services while
the OS reports online and a paused offline transport, then reconnect without
remounting chrome.
Opening a view alone does not clear its dot — reading or completing the represented
items does. The button's
accessible description is `Unread items` while its dot is active.

Wide touch Agents keeps its conversation list left of the selected session or
legacy chat; narrow touch opens the standalone conversation.

The Agents sidebar opens with a **Work** / **Code** switch (radio group
"Agents mode") under New, using the shared pill tabs on desktop; touch keeps
its existing tabs. Work is the default and the choice is remembered
per user across reloads. Work lists chat sessions and legacy chats; Code lists
coding sessions only, newest first. Each mode's empty state is its own ("No
conversations yet." / "No coding conversations yet."). Opening a session of the
other kind from outside Agents (a link, Home, Ask AI) switches the mode to match;
switching modes while a session is open returns to that mode's New conversation.
New agent sessions use one dot in the left slot for activity and notifications:
pulsing accent for starting/working, amber for waiting for input, and solid accent
for an unread dormant session. Read dormant sessions leave that slot empty.
Hover a row for its full title and activity label. Coding sessions show a second
line with repository, captured working branch (when available), and linked PR
number/status; non-coding sessions stay on one line. The starting branch is never
presented as the working branch. PR states come from synced GitHub data; an
unsynced PR shows its number without an assumed status. Missing metadata is omitted;
"Coding agent" is never substituted for a branch. There is no right-side dot in
Agents; Home keeps its sparkle and trailing unread dot. Only the selected row has
the selected background. Legacy chat rows keep their chat icon.
Use **Search conversations** beside the sidebar collapse icon to open a search
field above New and filter by title.
Results stay packed at the top with compact spacing, even with only a few matches;
clearing the search restores the list.
Its **New conversation** button opens the composer for the current mode with one
**Agent** selector on the right. In Work the selector lists Macro's models and
chat agents, and the composer stays on one line. In Code it lists coding agents
only, the composer opens expanded with the repository drawer below it, and the
greeting reads "What should we build?". New sessions use the selected agent's
default model and the URL for its kind. Home keeps its usual agent composer.
On the Agents page, Home, and the phone composer, picking an agent from the
composer's `@` menu selects it, switching to its mode (Chat or Code, also from
Auto); the mention stays in the prompt and the last agent picked wins. Mentioning
the agent already selected keeps its model pick, and a mention made while the
agent list loads applies once it arrives. An unavailable agent blocks Send with
its reason.
Opening an existing row restores its own kind and URL.
Right-click a conversation for Rename, Favorite, Copy link, Share, Delete, and
the other entity actions used on Home.

Desktop inner sidebars place the same full-width, outlined **New** pill directly
below the title. List toolbars use its compact version, including when the
sidebar is hidden. Collection toolbars keep their title and navigation left and
search/filter controls right. Projects uses the same sidebar navigation and
saved-view creation flow as Tasks, without additional tabs or a saved-view
selector in its header. Filter and view controls use the rounded, bordered button groups from the email thread toolbar;
New and Search have their own rounded, bordered backgrounds. Search starts as an
icon and expands into a compact field when clicked or opened with Cmd/Ctrl+F.
Closing it clears the query and returns to the icon. The action stays specific to
the view: Home returns to its starting pane and Email composes mail. With
`enable-chat-sidebar-sections` enabled, Chat opens one picker for existing
conversations, new channels, and direct messages; when disabled, Chat offers
separate channel and direct-message creation actions.
Calendar offers an event or call. Tasks offers
**Task**, **Project** (when enabled), and **Tag** in both the Tasks and Projects
lists. Customers offers Company, Contact, and Pipeline creation to members with CRM access. Reviews
uses the general creation menu. Agents keeps New above its Chat/Code mode tabs.
A desktop sidebar has a Search icon, immediately left of the collapse control,
only where the sidebar is itself the list being searched: Home, Chat, and
Agents. Click it to reveal the search field between the title and New, at the
same height as the New button; click again to hide it. The field focuses when
opened. Every other view searches from the expandable Search icon in its list
header.
That header field hands the keyboard to the results: `ArrowDown` or `Enter`
moves to the first row, where `j`/`k` and the arrows continue, and `Escape`
leaves the field with the search still on screen. `Escape` in the list clears
a selection but never the search, in every list header (Email, Tasks, Drive,
Home, Reviews, CRM, Bookings and the rest): only the field's X ends it.
`Cmd/Ctrl+F` returns to the field with the query selected. An empty field collapses on `Escape`.
Check it in Email, Tasks, Drive, and Projects, which land on the first row and
scroll it into view; a list without the shared list keys keeps the row it was
on. Where the view has no keyboard list on screen (Passwords, the booking
lists, Routines' Discover tab), or the search found no rows, `ArrowDown` and
`Enter` stay in the field, so typing goes on. A list that empties while its
search loads counts as having no rows until they arrive. `Enter` on one of Email's recent
searches still moves to the list, which lands on the first row once that
search's rows arrive.
Home's, Chat's and Agents' sidebar search fields follow the same rules, landing
on the first matching row of the sidebar list; `Escape` on an empty field
collapses it back to the Search icon, and no `Escape`, in the list or in the
preview or conversation beside it, clears the search. Home's and Agents'
fields stay open while their query filters the list, including after the
sidebar remounts (a window narrowed and widened again), and the Search icon
then closes the field and clears the query, as the field's X does in a list
header.
The Agents conversation list moves with `j`/`k` and the arrows through the rows
of its open sections (Open PRs, the conversation groups, Archived), with `Home`
and `End` for the ends; the row under the keyboard takes the hover fill.
`Enter` opens it as a click does and `Shift+Enter` opens it in a new split.
These keys belong to the sidebar only while focus is in it: pressed in the
conversation beside it, they stay with the conversation. As in every list view,
`Shift+Up`/`Shift+Down` belong to the list in that split, so moving to a split
above or below takes `Shift+K`/`Shift+J` there.
Mobile creation controls, search controls, and placement are unchanged.
When multiple desktop splits are open, a **Close** (X) button appears in the
sidebar title bar and closes that split, including
when the sidebar is an overlay in a narrow split. Verify with three splits:
open **Show navigation**, then use the sidebar's **Close** button without first
hiding navigation; only its owning split closes. The last logical split has no
sidebar close button.
A lone desktop split shows no X, in its header or its frame corner. On a
non-list content split, `Cmd+Esc` (or `Opt+Esc`) returns it to the most recent
list in its history, preserving that list’s state; if there is no prior list, it
opens Home. Excluded background panels do not count toward close eligibility.
These buttons and Home items activate on primary-button
press; keyboard activation remains supported. Home, Chat, Email,
Tasks, and other desktop navigation sidebars default to 256px; wide touch list
panes start at 403px. Each view type saves a manually resized navigation width
(`asidePreferenceKey`) and restores it after reloads, view switches, and in
other splits.

After dragging a view's inner sidebar divider (or using its arrow keys), resizing
the containing split preserves the chosen sidebar width while space permits.
Narrow splits may shrink or collapse the sidebar; widening restores its chosen
width for the mounted view.
Widening the sidebar while its split is constrained also reduces the main
content's soft width preference, so the next split resize keeps that choice
instead of snapping the sidebar back to its constrained width.

Split handles apply pointer movement once per animation frame and commit the
final position on release. Check a rapid drag followed by immediate release,
dragging at non-default zoom, and closing a split during a drag; later pointer
movement must not keep resizing the removed split. Arrow keys still resize
immediately, with Shift selecting the larger step.

A view's narrow/wide layout reads its width when it mounts, then applies later
split or window resizes on the next animation frame. Opening Home in either a
wide or narrow split must settle immediately, without sliding or growing its
content from zero width. Later split resizes still animate sidebar closure.
Open a channel beside Home, drag the split gutter across the narrow breakpoint,
and resize the window: the console should show no `ResizeObserver loop completed with
undelivered notifications` errors, and the sidebar should switch between docked
and overlay as the split crosses the breakpoint. Drive and other `virtua` lists
can still report it from the virtualizer's own observer.

Email, Tasks, and Agents use the same sidebar rows for inboxes, favorites,
and recent agent chats: 32px high on desktop and 44px on touch devices,
with regular-weight labels and consistent icon spacing.

Entity rows and navigation use Phosphor icons. Entity icons share one mapping
across lists, previews, and drag images, with regular and bold weights. Read email
uses an open envelope, calendar invitations use a calendar, and pull requests
retain their open/merged/closed glyphs and status colors. Direct messages may
show the other participant's avatar instead of a glyph.

### Universal Input in Command K and mobile Search

Home keeps its usual agent or classic chat composer.
PostHog **enable-universal-input** is the only control for Universal Input in
Command K and mobile Search. When enabled, the composer is available immediately;
there is no Settings page, account-domain restriction, or saved opt-out.
Deployed builds follow PostHog; locally, set it in the stack's flagPig dashboard.

Command K’s Lexical input supports rich text and **@** mentions; there are no formatting
or mention instruction cues and no Suggestions list beneath it. Its text is
Markdown, but every draft field except a body shows it as typed, without
Markdown escapes (`in_progress`, not `in\_progress`), names and addresses in
**Search for** and recipients included; inline code keeps its backslashes.
Type directly; predictions refresh while typing, at most once every 200 ms with
separate classification and field-extraction queues. Each queue keeps one request
in flight and coalesces updates to the latest text; field extraction never blocks
type prediction. Selecting text shows the formatting bar, whose buttons,
**More** and text style menus and link editor take clicks inside the dialog.
Formatting alone (bold, italic, inline code) refreshes nothing
in a search, so **Search for** keeps its extracted operators; other forms predict
again so their body keeps the formatting. The classifier chooses a form; extraction supplies its addressing
and outgoing body. It recognizes AI, global Macro search, email,
Markdown note, task, calendar event, or message/DM. The main editor keeps focus
while editable fields appear below it. **Content type** defaults to **Auto**;
the strongest candidate starts a draft even when the scores are close. Field
extraction uses Cloudflare Clairic when its Workers AI account/token are configured,
with Nemotron as the fallback for missing configuration, provider errors, timeouts,
or unusable results. Clairic selects text from the draft; it does not rewrite prose.
Nemotron separately extracts structured temporal expressions and exact source
spans for tasks and events. Rust resolves these against the request time and
timezone, including this/next calendar-week semantics. Only complete, valid suggestions enter the editable form.
Absent Clairic values remain empty; uncertain nonempty values and outgoing body
spans that end early use the existing fallback. Manual edits retain precedence.
Bug reports and prioritized problems count as tasks. **Cmd/Ctrl+Shift+Right** cycles through
types in likelihood order; **Cmd/Ctrl+Shift+Left** cycles backward. The icon and
type pill opens **Content type**; there is no Next type button. Choosing a type, cycling, or editing a field locks the type.
Opening action words (message, task, search/find, email, note, schedule/calendar,
ask/agent) strongly guide model classification; the body topic does not override
the requested action. This remains model interpretation, without a local prefix
parser. Open-ended questions, including internal history such as when we last
deployed, go to an agent unless search results are explicitly requested.
Completed predictions interpret the full draft: bare bug reports and
“Find and fix notification bug” can become tasks. Manual type choices and field
edits still lock the type. Addressing distinguishes the channel from actionable text
in its body. For example, “email julia” followed by “can we reschedule the thing
tomorrow? let the investors know” prepares an email to Julia with that outgoing
body. “Remind me to email Julia tomorrow” prepares a task instead.
In email mode, **Cc/Bcc** reveals the rows still hidden and puts the cursor in
the first of them; the button shows only while Cc or Bcc is hidden, including
after Command K reopens a kept draft.
Email mode offers **Save as draft** beside **Send email**. Typing and prediction
only update the open menu’s transient draft; they do not create email-service drafts.
**Save as draft** explicitly saves the visible email without sending it, including
unfinished emails with no subject, body, or recipients. Any supplied recipient
must resolve to an email address, and a connected inbox is required. A successful
save closes the menu and opens the saved draft when available; a
failed save preserves the input. **Send email** (or **Cmd/Ctrl+Enter**) saves the
email as a draft and sends that draft; a successful send closes the menu and
opens the sent thread. While the menu stays open on a failed save or send, a
retry uses the same draft rather than a second one; a retried send sends the
saved draft without saving it again. Choosing another inbox after a failed
send deletes that draft and saves a new one in the chosen inbox.
Search mode embeds Global Search's editor and result rows with highlighted
message snippets; there is no filter row. **Search for** holds the whole search,
as the Search view's field does: the extracted filters are written into it as
operators before the keywords, and it reads, draws and suggests operators the
same way. Until extraction answers it holds the words typed, with links and
mentions written as their text (a person picked with @ as their address).
Extraction first selects the search type, the kind of item the draft
asks for whoever wrote it and whatever it is about (“find documents written by
Teo” is a document search), or every kind when it names none. A request for what
someone wrote, made, shared or sent that names no kind is a document search, with
them as its author (“the contract sam sent me”), unless they emailed it (email) or
messaged, posted or said it (messages); other wording (“what sam forwarded me”)
still searches every kind. It then uses its schema:
Channels has In/From, whoever posted, said or messaged being the sender (“what
sam posted about the release” is `type:channel from:sam@… release`); Tasks has status, priority, assignees and creators; Calls
has In/From/attendance; Email has importance (written as `in:signal` or
`in:noise`) and connected inboxes; Documents have authors, who wrote, own or
shared them, written as `author:` beside `type:doc`. Other types extract
keywords. Task assignees and creators are distinct, a person named "me" (assigned
to me) is the viewer, written `assignee:me`, and unsupported filter wording
(including tags) remains in the keyword query, except that a document search
drops when the documents were written or shared, which it cannot filter (“the
frogs doc Teo shared with me last week” is `type:doc author:teo@… frogs`), and both models are prompted to leave the request itself out of the keywords (“find all the budget docs teo wrote last week” is `type:doc author:teo@… budget`). One that names only its author (“documents from teo”, “find docs by teo”) keeps no keywords, whichever model answered, while any other word the models leave keeps them all. Whoever shared or sent the documents is their author (“files sam shared with me about pricing” is `type:doc author:sam@… pricing`). With no sharer named, the fallback model keeps “shared with me” beside the topic, while Clairic answers the topic alone (“the onboarding docs shared with me” is `type:doc onboarding`). Results wait for extraction; no local language
parser strips commands or filter clauses. For example, “search messages from
Julia in #sales about budget” fills **Search for** with `type:channel in:#sales
from:julia@… budget`, resolving Julia through the people directory, with the
channel bound to its id as Search openers bind it. A person or channel the
extraction names that the directory resolves to no one or to several is
written as typed (`from:Pat`) and holds the search with “Choose a specific
person or channel for …”, so a guess never broadens it; so does a person the
model writes as an operator into its words, which no lookup asks about. A
`from:` the search reads as Mail's (a search that leaves channels and calls
out, such as `type:email` or `type:task`) takes a name and holds nothing.
Editing **Search for** makes its text the search, operators included: a held
person the edit leaves as written still holds it, a name typed after an
operator there is searched by name, as Search's own field does, and an
address still being typed (`from:pat@`) holds it. Later predictions
leave it as typed: an edited search asks for no extraction, so its results and
submission never wait for one. A sender with no keyword (“search channels for messages from
user@example.com”) lists their messages, newest first, through the search
service, since channel lists can't check senders; adding “about budget”
searches for “budget” from them. Submitting opens Search
on the same text.

Sender-only message scopes and speaker-only call scopes keep their operators
in **Search for** and go to the search service, which lists the sender's
messages and the speaker's call segments: channel/call browsing cannot enforce
those message-level filters, so no unfiltered browse results appear. **Search Macro** or **Cmd/Ctrl+Enter** (in the main input or in
**Search for**) opens Global Search on the same text, including when the Search view is already open: a Search split, the focused one first, takes the text and the keyboard instead of a second Search opening
(`createGlobalSearchOpener`; Command K closes without refocusing the split that
had focus). Shift on Command K's **Search for “…”** row opens a second Search beside when another split fits there (below the active split with Option+Shift, `duplicateWhenRoom`), and otherwise also goes to the open one. If extraction fails
or times out (or the client rejects its answer), **Search for** keeps the
typed words, without filters from an earlier extraction, and its results and submission run on them, while the draft
says automatic suggestions are unavailable; the person sees exactly what is
searched and can add operators.

Click a result or message snippet to open its actual location, or use **Up/Down**
and then **Enter**. Keyboard selection scrolls into view while the editor keeps
focus. **Shift+Enter** inserts a newline in the composer's main input, including
when Shift is released before Enter; neither key release opens the selected
result. Before Universal Input activates, Shift+Enter in the Command K search
input opens the selected result in a new split. Multiline input hides the
Macro logo and removes its reserved spacing so text uses the full width. **Escape** exits
result navigation; a second Escape closes the menu. In the composer, Escape first
closes an open editor menu (the formatting bar or one of its menus, a link,
mention or skill menu) or the focused field's open suggestion list (a
recipient field's, for example), and the next one closes Command K, keeping the
draft. The
link editor closes back to the formatting bar, so from it Command K closes on the
third Escape. The content type selector
uses the shared styled dropdown with a selection checkmark and platform-specific
shortcut tooltip. Search navigation and type cycling use the app's scoped
hotkey manager; inline editor menus take precedence.

Notes use the document composer's rich title, **Note body**, slash commands,
and tag picker below the main input. Note creation saves the visible body and
selected tags; manual edits, formatting, and tags survive later predictions within the open menu.
Messages use the channel composer's rich editor and recipient chips. There is
no formatting button or toolbar row; keyboard formatting remains available. Choose existing people or one channel; external email addresses are for
email mode. Authored mentions are included when sending a message.
AI uses the existing agent/model picker, including connection and agent creation
entries; the main Universal Input remains its prompt.
The model picker supports searching on desktop and touch layouts. Escape closes
the picker while keeping Command K and its prompt open.
Task extraction waits for the field catalog before sending available names/options;
classification continues independently while it loads. Task creation uses those
definitions to retain all selected assignees. Explicit priority,
status, assignees, project, and other supported task properties populate their
pills rather than remaining as metadata lines in the description. For example,
“notification click not going to target … priority urgent” displays **Urgent**.
Unresolved or ambiguous values require a choice; manual property edits survive
later predictions. Task assignees resolve against the directory independently of
the visible suggestion page. A name matching multiple people remains
unresolved, including a full name that is another person's first name. Incomplete
offline evidence cannot select an assignee; reconnecting can resolve the same draft.
A manual selection or clearing the assignee overrides that inference. Task fields
stay in sync as typing continues; submission retains the resolved identities while
creation metadata loads and rechecks the account before starting task creation.
Select **Auto** to resume detection; manually edited fields remain yours.

**Enter** inserts a newline. **Cmd/Ctrl+Enter** or the labeled action button
submits only the currently displayed, complete action. There is no queued send
while inference is pending. Email and message modes show their outgoing body
and resolved recipients. Recipient, guest and search names resolve against complete
per-label directory evidence, not just the first suggestion page. They prefer an
exact full name before a unique first name; a comma-bearing model name remains
one person rather than turning into multiple recipients. Ambiguous or incomplete
offline names require a specific choice; reconnecting can resolve the same draft. A complete
email address never resolves through another person's display-name alias. Email,
message and guest pickers have independent bounded windows, and chosen labels stay
visible while explicit identity lookup finishes. Changing a field invalidates its
previous choice snapshot; unresolved search constraints cannot broaden a search. Email uses the Email Composer's inbox picker, recipient
chips with address completion, separate Cc/Bcc controls, subject control, rich Markdown editor, and HTML
preparation for delivery. Task creation uses the task composer's rich title,
Markdown description, and editable property pills, including Due date, and the
same **Customer / Contact** pill as the task composer when its flags are on (see
[tasks](tasks.md)). Extraction never fills that pill.
Calendar uses the event composer's date/time popovers and calendar, guest, and
location and recurrence pills, including the calendar's own custom repeat editor.
Manual recurrence choices, including Does not repeat, survive later predictions.
All these controls preserve manual edits during inference.
The event draft keeps time in the person's own zone, as the composer does a new
event: their time zone setting, else the device's. Extraction resolves "tomorrow
at 3pm" there, the draft shows that zone under its times, and its repeat rule
reads its weekday there, so a weekly series keeps its hour across daylight
saving. It speaks the interface language whole, with the composer's messages:
its labels, menus, date picker, repeat editor and the reason **Create event**
is disabled. **Cmd/Ctrl+Enter** creates the event from any of its fields,
the description and an open time or location field included.
The submit shortcut is shown beside the
action label in its button. Ambiguous names require a specific selection. Calendar
shows the absolute date, time, timezone, calendar, and invitees. For example,
“Call John at 3pm tomorrow” becomes a one-hour event at 3 PM tomorrow with no
invitation; inviting John requires an explicit invitation request or guest edit.
Bare hours use a reasonable default (1–7 PM, 8–11 AM, 12 noon). For example,
“call with Julia tomorrow at 7” becomes 7 PM tomorrow for one hour. A time with
no day is its next occurrence: “sync at 3pm” is 3 PM today, or tomorrow once 3 PM
has passed, and a task deadline “by 3pm” resolves the same way. An assumption
cue beneath the date/time range draws attention to the inferred AM/PM; editing the start
time removes that cue. The temporal model identifies clock facts, explicit AM/PM and day parts;
Rust resolves them, marks assumed AM/PM, validates timestamps and supplies
a one-hour end when absent. Explicit equal or reversed ends remain unresolved. Extraction suggestions remain
editable and require review, particularly when using the preview Clairic model.
This flow creates new emails/events/tasks; replying, forwarding and updating
existing entities remain follow-up scope.
Relative starts such as “in 30 minutes” do not set the event's duration;
“in 30 minutes for 15 minutes” creates a 15-minute event. An ISO date such as
“2026-10-10 at 7pm” still uses the default one-hour duration.

Drafts live in memory only. Dismissing Command K (Esc, a click outside, Cmd+K)
keeps an unsent draft for its next opening on All, with its type, **Search for**
and other fields as they were. Only what had not finished, or had failed, is
predicted again. Once its words change it is predicted afresh, keeping a type
chosen by hand and any field edited by hand. Failed
inference allows manual type selection and field entry; failed submission keeps
the open draft. Successful actions close the menu;
reopening starts with a blank query. AI and search navigate immediately. Attached
AI context must be removed before submitting another type. Home, Agents, and
mobile Home retain their usual composers and navigation behavior. Browser
fixtures use recording-only writes; real email/message buttons send to the
displayed recipients.
If email has no connected account or Event has no writable calendar, **Connect
Google** opens Google's consent flow for Gmail and calendar access together.
Complete consent in the Google browser page, then reopen Command K to compose.

## List-row dragging

Soup rows initialize dragging on the first primary-button press; a preparatory
hover is not required. While searching, rows register eagerly.
Verify first-press dragging after navigation as well as ordinary row clicks and
right-click menus. A completed drop can move or copy real data; use a disposable
test item when verifying drop actions.

Split-header, folder, file-upload, and conversation drop targets use plain color
overlays with small sans-serif hints in fully rounded pills. Invalid file drops
use the failure background color. Cancel the drag to inspect these hints without
uploading or moving anything.

## Favorites

Use an entity's command/context menu to add or remove it from Favorites. Documents, chats,
agent sessions, projects, email threads, channels, calls, CRM companies, CRM contacts,
databases, and forms support toggling; database and form favorites appear in Drive's
sidebar. Individual channel messages and pull requests are not favoritable. A
favorited agent session disappears from the list once the session is deleted.

Channel favorites show the same channel picture as regular channel rows, with
the channel icon as a fallback when no picture is available. Direct-message
favorites use the participant's avatar when available and the entity icon
otherwise. Cached pictures remain visible when a background picture query
rejects with an error; an omitted or unavailable channel preview uses the
fallback icon.

Favorites in Chat, Tasks, Drive, and Reviews show an accent dot while their entity
has unread notifications. Chat favorites use the same unread state as the regular
channel rows in both sidebar designs. Reading or completing those notifications
clears the dot; a failed read restores it.

With the GraphQL local cache enabled, cached favorites remain visible when offline
or when a background refresh fails. Toggle and reorder success while offline means
the change was accepted into the durable queue, not yet confirmed by the server.
Removing then re-adding an item appends it to the end; those operations are replayed
in order. A newer queued reorder replaces an older queued reorder. Server-rejected
changes roll back rather than becoming committed local favorites.

## Create menu

On desktop, the rail **Create** button, **C**, and the command menu’s **Create**
entry open a single launcher pane at standard dialog width, even on the first
open after a reload. Selecting **Create** closes the command menu and hands
focus to the launcher. Individual creation commands remain searchable in the
command menu. The left side is one continuous list without section labels or
gaps. Up to three recently used choices appear
first, followed by the remaining choices in this order: **Docs** (Document, Snippet, PowerPoint), **Organization**
(Folder), **Design** (Canvas, Design, Photoshop file, Illustrator file), **Data**
(Database, Spreadsheet, Form), **Comms** (Email, Message, Channel, Call), **Tasks**
(Task, Project, Reminder), **AI** (Agent, Routine, Skill), and **Other** (Code and
any uncategorized entries). Only available entries appear.
Recent items appear only at the top, not again in their categories. With no
history, the list starts with Document. Hover or keyboard navigation updates the right detail panel;
click a row or press Enter to start that creation flow. List icons are monochrome:
muted normally and full ink on the selected row. The detail panel centers
its block-colored icon tile with a solid theme-aware fill and shared glass rim,
and description over
the shared onboarding grain. Light mode uses near-black icons and neutral, quieter grain and glow, with
the homepage composer’s fill, border and shadow. Dark-mode dots and glow use
the same shared block-icon color as the tile, rather than the workspace accent. Descriptions use two authored
lines at desktop width, with a slightly shorter second line; narrow panels
allow the text to wrap further. The **Create [type]** button
sits 8px inside the bottom-right corner as a 32px-tall pill. Its 16px
radius plus the inset matches the modal’s 24px radius. It uses
a white fill in dark mode, black in light mode, medium-weight text, and a bare
Enter symbol without a keycap. Footer keyboard hints are borderless.
Visual references: [dark](media/command/create-menu-polished-dark.png) and
[light](media/command/create-menu-polished-light.png).
A vertical divider separates it from the list. In direct shortcut mode, the
shortcut sequence (such as **C then T** for Task) appears below the centered
detail content. The Create button includes the Enter shortcut. Holding Shift
relabels the button **Create in new split** with Shift+Enter; clicking while
holding Shift uses the same new-split behavior where supported.

The **Search mode** toggle (or **/**) switches between direct entity shortcuts
shown beside each choice and the standard create search input. Search mode is
the default; the preference persists across opens. Search filters both Recents
and categories; a recent choice appears only under Recents, not again in its
category. Up/Down moves through the displayed order and scrolls the selected row into view; Left/Right
edits the search input. Enter creates the selected item, Shift+Enter opens it in a
new split where supported, and Escape closes the launcher. With Search mode on,
typing a letter searches even if **C** is still held, the menu is still opening,
or the toggle or dialog has focus. With Search mode off, **C then E** creates an
email. Switching modes preserves selection and dimensions.

The detailed layout replaces the old desktop launcher, including the onboarding
Create lesson. The PostHog flag `enable-carousel-create-menu` opts into the
carousel instead. If the flag is off, unknown, or loading when the menu opens,
it uses the detailed layout. Flag updates apply the next time the menu opens.
For local testing, set `VITE_ENABLE_CAROUSEL_CREATE_MENU=true` (or `false` to force
the detailed layout). The carousel shares creation actions, recents ordering,
search mode, and shortcuts; Left/Right also navigates its cards outside search.
The inline `/app/debug/create-menu-demo` keeps all three layouts for comparison
without creating data. Mobile continues to use its create sheet.

On mobile, the bottom dock defaults to Notifications, Calendar, Email, Channels,
Agents, Files, Tasks, Calls, Customers, Reviews, Scheduling,
and External. Feature-gated views
appear only when enabled. The navigation island measures its width and fits as
many fixed-size app buttons as possible, reserving room for More. Search stays
in its own island at the right edge and opens the persistent Search… input and
entity category pills (see [Search](search.md)). Once every view fits, the
navigation island stops growing.

The current view's button is full ink while the rest of the island dims; views
with a filled glyph also swap to it. Tapping it again while an open item hides
the view's list (a stacked thread, task or file on a phone) returns to the list,
as the item's Back does; at the list it changes nothing. More carries that selected state while the
open view is one of the destinations it hides, so the island always shows where
you are. Search, on its own island, stays an action at full ink.

Notifications, Email, and Channels get unread indicators from the same
`useNavigationUnread` hook as the desktop sidebar. Their accent dots clear when
the represented items are read or completed. Overflow destinations keep their
dots in More, and More itself has a dot when any hidden destination is unread.
Resizing or reordering moves the indicator with its destination. See
[Notifications](notifications.md#notifications-view--appnotifications) for the
source of the dots and the opt-in for unread numbers.

Open **More views → Customize dock** to change the order. Drag a row's handle immediately,
without holding first, and move it across the **In dock** / **In More** boundary. The counts use the
same live measurement as the dock and update on resize or rotation. Swiping
elsewhere on a row scrolls normally; dragging a handle scrolls at the list's
edges. Neighboring rows slide into their new positions during a drag, with
reduced motion respected. A tap or small finger movement leaves the order unchanged.
Keyboard users can focus a handle and press Up/Down; Escape during a drag
cancels it. Changes save immediately per user on this device and survive reload.
Search and More stay fixed. Settings and Customize dock stay in More, followed
by overflow destinations in their saved order. **Back to More views** returns to
the menu; **Done** closes the drawer.

Reviews and Scheduling can be moved into the dock when enabled. Scheduling
opens `/app/scheduling`, highlights while active, and uses header islands for its
section and Personal/team owner drawers; it does not add a search-scope pill.

No dock, Search, filter pill, or create-menu tap triggers haptics. Buttons
activate on click/release. Holding a button only shows its pressed state;
cancelling the touch does not navigate. More views also opens on release so
holding its trigger cannot drag or dismiss the opening sheet. Mouse, keyboard,
and assistive activation use the normal click behavior.

The dock's More views menu uses the same rounded glass bottom sheet as filters,
with a blurred backdrop, drag handle, and an even 8px outer inset. The home
indicator clearance sits inside the sheet. Tap a row to select; tap outside, swipe down, or press Escape to dismiss.
The ellipsis (**More tabs**) button on non-scrolling pill strips opens the same
drawer on release. Tap a tab to select it and close the drawer; the selected tab
moves into the visible strip. Holding and sliding from the trigger does not select
a row. The **Views** and **Tabs** footer buttons dismiss their respective drawers.
Settings opens its own glass sheet with a grouped main page. Select a settings
section, use **Back to settings** to return, or **Close settings** in the top
right to dismiss without changing the underlying app view.
Opening Settings again starts at the grouped main page. In-app actions that
request a specific section open that section
directly in the sheet without replacing the current view or changing its URL.
If a requested section is unavailable, the sheet shows an unavailable message
and a **Back to settings** button that returns to the grouped main page.

CRM Companies and People are list-only on every device. The mobile
**+ Company** button opens the company-creation sheet.

The labeled glass button one row above Search opens the current page's creation
flow directly: **+ Task** on Tasks, **+ Email** on Email, **+ Message** on Channels,
**+ Document** on Files, and **+ Event** on Calendar. On Notifications,
**+ New** opens a blurred backdrop and a stack of glass actions: Email, Message,
Document, Event, Task, More. Unavailable launcher actions are omitted. The plus rotates into an X; tap it or the backdrop,
or press Escape, to dismiss. More opens the full create menu as a glass bottom
sheet on mobile, with broad, screen-scaled corners and an even 8px outer inset;
home-indicator clearance is inside the glass. The mobile full menu is a scrollable
list of available create actions ordered by recent usage, with a Close create menu
button and no search field. Desktop retains search and keyboard controls. Other views
show **+ New** for that full menu. Only Agents has the floating AI composer,
which fills the row with no duplicate create action. Other views keep their
right-aligned New button without an AI input. The row
hides during search, when a page supplies its own reply or compose controls
(including the full-screen new-email composer, whose send actions sit in its
header), or when an editable field outside Ask AI is focused on a touch device. The AI draft
is preserved when the row returns.
The New button also hides while the software keyboard is open or a live call
view is in the foreground. Leaving the call view restores the current page's
action, even if the call continues in the background.
Active phone calls hide the bottom dock but retain the channel header island.
Their Back button returns to the app while the call continues; tablets keep app
chrome. Phone media controls sit below the video and remain visible while idle.
Away from the Call tab, the call island sits above the dock. Desktop uses the
rail's call popover and a draggable mini player; see [Calls](calls.md).
After closing mobile search with the keyboard open or leaving a focused editor,
verify that the current view’s New action returns once the keyboard closes.
Removing the focused editor must not leave the action hidden on subsequent views.

Mobile drawers and floating dialogs share this inset glass sheet treatment,
including filters, task/event creation, file/message actions, sharing, and model
pickers. On phones, non-fullscreen dialogs use the shared drawer without an X
button: drag the handle down, tap the backdrop, or press Escape to dismiss.
Explicit actions such as Cancel or Later remain available. Closing returns focus
to the opener unless the flow supplies its own focus destination. With the
keyboard open, the sheet stays 8px above it and its body scrolls to keep inputs
and actions reachable. Fullscreen takeovers retain their fullscreen layout.

Filter sheets have a visible heading and Close filters button. Sort and filter
options use rounded rows with trailing checkmarks; accordion sections retain
their selection counts. Clear all resets selections without dismissing the sheet.
In Soup-based list toolbars, Assignee and Created by menus and filter chips load
suggestions only while open, and list further pages as they scroll; selected and unavailable
saved IDs remain selected across searches. Me remains available, Assignee also has
Unassigned, and Only changes its own filter group. Clearing a creator refinement on Owned
restores the Owned constraint. Chip labels resolve separately while menus are closed.
Calendar settings and the month picker use the same translucent groups and
rounded selection highlights. Calendar visibility and Show weekends are checkbox
rows; period, week start, time format, and month choices show trailing checkmarks.

All popover splits open as bottom drawers on touch devices and dialogs
on desktop, including task, project, calendar event, skill, and agent session composers.

Hovering an `@user` mention or a profile picture on desktop opens the user card:
the person's name and email above Copy email, Copy name, Open contact (CRM teams
only), DM, and Assign task. An agent's or bot's card offers Settings instead of
DM when the viewer can configure it: Macro opens Settings → Agents, an agent the
viewer manages opens straight into its Edit agent form, and a plain bot opens
its page under Settings → Bots. An agent's avatar beside its channel messages
opens the same card. Touch devices have no hover, so tapping the mention
or the picture opens that same card as a bottom sheet; any action there runs and
dismisses the sheet. Desktop keeps click-to-DM on the picture itself, which touch
drops in favour of the card's DM action. DM, the picture click, channel and call
participants, and people in Cmd+K open the existing DM. Without one they open
the DM anyway, as an empty DM under a temporary `pending-dm-` id that nothing on
the server knows; the first message creates the DM and replaces it, so opening
someone never adds an empty DM to either person's list. See
[Empty direct messages](channels.md#empty-direct-messages).

`Create` button (top-left) opens a menu of: Email E, Routine U, Agent A, Skill K,
Document D, Task T, Project P, Snippet S, Message M, Channel G, Call C, Canvas N, Folder F, Code O.
Document navigates straight into a new doc; Task, Project, and Channel open dialogs.
When calls are enabled, `C C` (Create → Call) opens `/app/meet/new`. The call is
created only after `Start call`; Escape closes the Create menu.
Project opens the native project composer; Folder remains the Files folder action.

## Mobile glass feedback

Glass buttons, inputs, the dock, and header islands look and respond the same
in the iOS app, the Android app, and a mobile browser. Their edge is an even 1px
hairline with no bevel or highlight, and a press shows the normal tap feedback:
surfaces do not grow, spotlight, or trigger haptics. Haptics in the native apps
confirm only gestures: a long press, a swipe row or pull to refresh crossing its
threshold, and reordering the dock in Customize dock.

## Routines

Open **Agents → Routines**, or **Go to Routines** in the command menu (no `g`
letter; always the list, even from an open routine),
for your routines. Opening a routine updates the URL
to `/app/routines/<uuid>` while keeping the Agents workspace. Reloading a detail
URL restores that routine; browser Back and Forward restore the list or detail.
Existing `/app/automation/<uuid>` links resolve to the canonical routine URL.
Saved split layouts and document/channel/spreadsheet mentions using the old
block name also open routines; newly copied links use `/app/routines/<uuid>`.
On the legacy Agents screen, use the **Routines** button above the list. On touch devices,
`/app/routines` opens the routines list directly, and the Agents sidebar entry is also available in **Settings → Routines** (on phones **More views → Settings →
Routines**): tapping a routine closes the settings sheet and opens it, and
**Create routine** opens the composer.

A routine one of another routine's runs created (from a code step or the
Ask AI step's session, while that run was in progress) is its **sub-routine**
and is not a row of its own. On desktop the creating routine's card ends its last line with **· N
sub-routines**; they are listed on its page. Touch devices list top-level
routines only. The creating routine's page has a **Created by this routine** section
after its settings: the active sub-routines (name, trigger, **Active** /
**Paused** / **Running**), then **Finished: N** with **Show finished** for the
one-time ones that have run (the newest 200), each row opening that routine,
whose **Runs** tab has its run. A sub-routine's page reads **Created by
<name>** under its title (a link to the creator) and its **Routine actions**
menu has **Keep as my routine**, which moves it to the main list and stops it
pausing or being deleted with its creator. Switching a creator off pauses its
sub-routines and switching it on resumes only those; deleting it deletes them,
and the delete dialog says **The N routines it created will be deleted too.**
In a run's details, **Created or spawned again** lists the sub-routines that
run created or replaced by key.

A routine with steps can define the sub-routines its runs start (its task's
`sub_routines`; code starts one with `subRoutines.<id>.spawn(...)`). Its
**Steps** section shows each definition indented under the first code step
that starts it, as a group named **Sub-routine <name>**: its icon (a button
that opens the icon picker when routine appearance is on), its name (edited in
place), a pill for what starts it (**Once · dynamic time**, **Once · N min
later**, **Repeats · <schedule>**), **Started with** and the inputs each spawn
gives it, then its own step cards, whose knobs, Ask AI instructions, order and
**Show code** work as the routine's own, with no **Add step**; its last step
can't be deleted, and an Ask AI step can't be duplicated (here or in the
routine). A step that starts a sibling with `macro.routines.spawn('<id>', ...)`
places that definition too. Definitions no step starts follow the steps under
**Sub-routines no step starts yet**. Edits save with the routine; removing the
last definition sends `sub_routines: []`, and a spawned routine's `inputs` are
sent back as stored. A drafted routine whose sub-routine code fails the type
check shows the problems on that sub-routine's step and can't be saved until it
is drafted again. A step whose code still creates a routine inline with
`macro.routines.create({...})` shows that routine read-only under it (name,
**Once** / **Repeats**, its prompt) with a note to ask AI to define it as a
sub-routine.
Adding sub-routines to a routine that doesn't define any yet needs the owner's
`enable-routine-sub-routines` flag (on locally without it); without it the save
is refused with a note to start follow-up routines with
`macro.routines.create` instead. A routine that already defines sub-routines
saves its edits either way.

On desktop, the list's top bar has **Routines** on the left, with **All** and **Discover**
when suggestions are enabled. **Create routine** and search are on the right.
**Cmd/Ctrl+F** focuses search, which matches name, Trigger and Steps.

With a pointer, **All** and **Discover** center their content in a
width-constrained column. Use the **On only** switch at the right of **Your routines**
to show enabled routines. The section groups cards under
**When something happens** and **On a schedule**, each heading with its count.
Above suggestions on **All**, the **Draft a routine** prompt rotates examples of
what to draft while it is empty and unfocused. Enter a routine description
and press Enter or choose **Draft it**, the arrow button. Background drafts
show progress in **New routine**, then open for review before saving.
The grid fits up to three cards per row and drops columns in narrower panes.
A card shows a tile with the routine's icon tinted by its colour (or its
trigger's area, grey while off), its name with room for two lines, its
**…** menu and an on/off switch. The line below the name says:

- what starts it and its last run, such as **Weekdays at 9:00 AM · Ran 9:00
  AM** after a green dot (grey for a skipped or stopped run), or **Not run
  yet**, then **· N sub-routines** when its runs created any;
- **Running now** with a spinning mark and, for its owner, **Stop** (named
  **Stop the run of <name>**), which ends the run in progress; it reads **Stopping…** until the
  run ends (**Stop** comes back after 15 seconds if that end never arrives),
  and the run's details then say it was stopped;
- **Failed <when> · <why>** in failure colour, the whole reason in a tooltip;
- **<trigger> · Off** while it is off.

Clicking a card opens the routine in the same pane. Switching one off shows
**<name> is off**, **Its settings and past runs are kept**, with **Undo**,
which switches it back on (no Undo while a run is in progress or once a
one-time routine has run, which its switch can't turn back on). With no routines, the page shows **Nothing is
running yet** with **New routine** and, where suggestions are on, **Browse
Discover**, which opens the Discover tab.

When `enable-routine-starter-templates` is on (on in development; PostHog
decides in deployed environments), **Templates** above the routines shows the
catalog's first four available template cards (icon, name, one line and its
trigger → first step, such as **New email → Label with AI**) with **All
templates** at the right, which opens New routine's start screen. A card opens
New routine already filled in from that template. The desktop strip hides
while searching. With `enable-routine-suggestions` on, suggestions take the
desktop strip's place: **Suggested for you** (**Start with one of these** for someone
with no routines) above the routines on **All** previews up to three
suggestions. Each card has a short description and a labeled action.
**Turn on** saves a ready-to-run suggestion and **Edit** opens its settings.
**Use template** and **Review draft** open the editor before saving.
**Browse Discover** opens **Discover**. Discover uses the same
centered column and compact cards as **All**, with up to three cards per row.
It shows every suggestion (AI's first, then Macro's), then the templates no
suggestion already offers. **All** and the area tabs (`Suggestion area`) filter
the library alongside the list's search. On desktop, Discover's tab carries a
violet dot while it has AI picks this browser hasn't shown there. Opening or leaving it
marks them seen. The [sidebar dialog cards](setup-cards.md#suggested-routines)
show more details and support edits inside the cards.

On touch devices, **All** and **Discover** use the same pill row as Inbox.
**All** shows the saved cards in one column, grouped under **When something
happens** and **On a schedule**. Tap a card to open it or use its switch to
turn it on or off. **Discover** holds the template library and suggestions.
It is available when starter templates or routine suggestions are enabled.

Tap **Search routines** to replace the pills with a focused search field.
It filters the current tab as you type. **Cancel** clears the query.
Android Back or Escape returns to the pills and keeps the query for the next
search. Opening a routine and going back restores the search results.
In a draft, the floating **New** button hides so **Create routine** is
available at the bottom.

Right-clicking a row (a long press on a tablet) opens its menu, and the row
stays highlighted while it is open: **Open in new split** (disabled without
room for another split) and **Open in new tab** (with desktop tabs); **Run
now** (disabled while it runs or a run is starting; a toast says **Run
started**) and **Turn off** / **Turn on** (the switch's rules); **Duplicate**
(the routine page's copy: same steps, triggers, description, run visibility and
on/off state, named "<name> copy"; it stays in the list with a **Duplicated**
toast whose **Open** opens the copy) and, on a sub-routine, **Keep as my
routine**; **Copy Link**, **Copy ID**, **Share**; then **Delete**, which confirms first and names the sub-routines
deleted with it. A routine someone else owns offers the open entries, **Copy
Link** and **Copy ID**. On a phone a long press opens the same actions in a
drawer under the routine's name, without the split and tab entries, in Agents
and in **Settings → Routines** alike. Renaming and changing the icon stay on the
routine's page.

Open the routine and use its **Runs** tab to see past runs. **Show runs in
Home and Agents** (a switch under **Runs & notifications** on the routine's
page; **Runs hidden** / **Runs shown** chip in New routine) decides where its
runs appear. Off (the default) keeps them off Home and out of the Agents sidebar
until **Show hidden routine runs** is checked in the Agents filter menu. On lists them on Home and in
Agents like the owner's own sessions. The setting applies to runs
that start after it changes. A run that finishes normally sends no
notification; a failed or cut-short run, a question the agent asks, a held tool
approval, and people the routine's prompt mentions still notify.
The prompt's `@` menu also lists agents. Mentioning one only names it for the
routine: it doesn't start the agent or notify anyone.

**Create → Routine** (U), **New** in the list and **Create routine** open **New
routine** in the same popover host as task and project creation. The desktop
popover offers a **Describe your routine** box with **Draft it** (AI fills in
the name, triggers and steps from a sentence such as "When an invoice arrives,
label it Finance and make a task to pay it", finding the labels, tags,
channels, folders, people and agents it names with the user's access; one it
can't find, or that matches several, is left for the user to pick, and
anything it had to create for the routine, such as a new database, is listed
on the review; an **Ask AI** step it writes requires the connected apps it
uses, and an app it needs that the user hasn't connected is listed under
**Connections** as not connected, with **Connect**), **Templates** (with
`enable-routine-starter-templates` on) shows the first four available
templates as compact cards. **Browse Discover** opens the full library where
Discover is available. Elsewhere, **Show all templates** expands the preview.
**Use template** opens the editor with the template's
steps and schedule. **Start fresh** opens a blank editor.

On touch devices, the floating **Routine** button and the header's **Create
routine** button open the same AI creation sheet. Describe what should happen
and when, then choose **Draft it**. Templates are in **Discover**.

Drafting, choosing a template, or setting it up manually opens the new
routine's page at `/app/routines/new`, as do the list's template cards directly. That page is
laid out like a saved routine's (**Routines → New routine**, no tabs): an
editable name and description (a drafted routine starts with the
sentence it came from, a template with its description), **Enabled**, then
**Trigger**, **Steps**, **Connections** and **Runs & notifications**, ending
with **Cancel** (returns to the list, first asking **Discard this routine?**
with **Discard** / **Keep editing** once it has a name, description, trigger or
step) and **Create routine**, which saves it and opens its page in the same
pane. Nothing is written before **Create routine**. The unsent draft is kept for
three minutes after the last edit, so reloading `/app/routines/new` resumes it;
starting another routine (the creator or a template card) while the page is
open replaces it with the new one. A routine
whose only step is **Ask AI** saves in the original single-agent form.

**Steps.** A routine runs its steps in order and stops at the first failed
step. There are two kinds. **Code** steps run TypeScript against Macro's SDK;
AI writes them (**Draft it**, the starter templates, or a conversation about
the routine), and they run with the owner's access. Each shows the sentence
of what it does, with its values to change; its code is in the step's ⋯ menu. Code, type-check problems, code changes, a paused routine's reason and proposed update, a run's step output and a failed run's errors can be selected and copied. **Ask AI** hands the run to a model or agent with instructions; it sees
the triggering event and what earlier steps returned, a routine has one, and
its required apps go to it. The tray under the last step card (like the tray
under Home's composer) holds **Then… say what should happen next**, where AI
adds the next step; where AI can't write steps it is **Add step**, which
offers **Ask AI** while the routine has none.

Steps are numbered, labelled groups. A code step (title with a **Code** badge)
always shows its sentence with its values, never folding. An **Ask AI** step
reads as one line closed (the first line of its instructions); click its
header to open or close it. New steps and a routine's only step start open. On a routine's page the **Steps** heading carries how
many AI calls a run makes (**1 AI call per email**); what runs did is on the
**Runs** tab, not on the steps. Each step's ⋯ menu has, for code steps, **Edit**
(opens **Change this step** in the card) and **Show code** / **Hide code**,
then **Move up** /
**Move down** (also Alt/⌥+↑/↓ on the card outside its text fields, keeping
focus on the moved card), **Duplicate** and **Delete step**.

**Add trigger** opens a menu with **Search triggers** and one row per kind:
**Schedule** (**On a schedule**, **Once**), **Email**, **Tasks**, **Channels**,
**Documents**, **Calls** and **GitHub**. Each row opens a submenu of its events, each with a
one-line description of what makes it fire. Typing flattens the list: a typed
schedule such as **every weekday at 9am** becomes the top row with its time
zone, and matching events show their group at the right. Arrow keys, Enter and
Escape work throughout. On phones there are no submenus: tapping a kind drills
in place, with a back row. **On a schedule** opens a panel with **Describe it**
(a check shows when it's understood), **Repeat** (Hourly, Daily, Weekly,
Monthly, Cron), **On** (day buttons S M T W T F S), **At** and **Time zone**.
**Once** offers Macro's natural date search (**tomorrow 9am**, **in 2 hours**)
and **Custom date and time…**. Click **Add trigger** in the panel to confirm.
Recurring schedules retain their time zones; one-off times use the browser's
local time. A one-off saves a `once` trigger (`{type: 'once', at}`, the same one
agents create through the SDK to check back later), runs within about a second
of its time, runs as soon as it is saved when the time has passed, and then
shows **Completed**.

On a routine's page each trigger reads as a sentence of tokens: the event
(**New email received**) or schedule (**Weekdays at 9:00 AM**), then **in** and
what it watches (**Your inbox**, or a channel, document or task picker that
saves as soon as you pick). The event token opens the same menu to switch to
another event (keeping what still applies: a GitHub trigger keeps its
repositories, bot setting and filters you added; choosing the current event
changes nothing), with **Remove trigger** at the end;
a schedule token opens its panel (a bottom sheet on phones), where **Done**
applies changes, **Cancel** leaves it unchanged and **Remove trigger** removes
it. Filters hang below on a
connector: **✦ Only if | question | ×** for an AI check, or **+ Filter** to add
one. Triggers are separated by **or**. **Add trigger** sits in the tray under
the card (on its own before there are triggers).

Event triggers appear only for users with the `enable-event-routines` PostHog
flag; without it, **Add trigger** offers schedules only. The event menu groups
Macro activity triggers by surface:

- **Channels:** **Channel created**, **Message sent in channel**, and **@ mentioned in channel**.
- **Documents:** **Document created** and **Document deleted**. Tasks are separate.
- **Tasks:** **Task created**, **Status changed**, **Priority changed**, **Assignees changed**, **Due date changed**, **Project changed**, **Effort changed**, and **Any property changed**. Under **Changes to**, choose the values that start the routine, such as **Completed**, or leave **Any status**. A value counts only when the change adds it. Tags aren't properties and have no trigger. With the `enable-task-date-triggers` flag (on in dev), **Task is due** and **Task starts** run when a task's due or start date arrives: at its time, or at 9:00 on its day in the task owner's time zone (their default time zone setting, else their primary calendar's) when it has no time. They follow the date when it moves, skip tasks completed, canceled or in the Trash by then, and never fire for a date set after its moment; **Task starts** also needs `enable-task-start-date`. Whoever set the date, an agent or a routine included, the date arriving still starts the routine.
- **Email:** **New email received** in any of the routine owner's inboxes (their own and each one delegated to them), excluding spam, trash, drafts, and historical imports. Its scope reads **Your inbox**, or **Your inboxes** once the owner reads more than one; **+ Filter** → **Inbox** narrows it (below). **Email labeled** (with the `enable-email-labeled-trigger` flag, on in dev) runs when a thread in those inboxes gets a Gmail label or Outlook category no other message in it had, as mail arrives or later; labels an agent or routine adds don't count. Its panel shows **Labels**: **Any label**, the chosen labels as pills (click one to remove it), and **Choose labels**, which opens a search box and each inbox's labels as checkboxes, nested by name for Gmail and grouped by address when there are several inboxes. The chip reads **with Any label**, the label names, or **N labels**; **+ Filter** → **Inbox** narrows it as it does new email.
- **Calls:** **Call started**, for calls the routine owner starts (receives the call and who has joined so far); and **Call ended**, for channel calls and meetings the owner joined (receives participants and transcript, cut short for long calls).
- **GitHub:** presets for **Workflow failed**, **Workflow finished**, **Pull request opened**, **Pull request merged**, **Review requested**, **Review submitted**, **Issue opened**, **Comment added**, **Code pushed**, **Release published**, and **Any GitHub event**, from repositories Macro's GitHub app reaches for the routine owner. Until the owner connects GitHub, the group shows **Connect GitHub** instead.

For messages, mentions, deletion, and task changes, use **Applies to** in the
same panel to choose any accessible item or specific channels/documents/tasks.
Specific-item pickers append later loaded pages as they scroll (or on PageDown).
Creation triggers cover newly created accessible items; email covers the owner's inboxes;
**Call started** shows **Calls you start** and **Call ended** shows **Calls you
join** — neither has an item picker. Calls the owner did not start never trigger
**Call started**; calls they did not join never trigger **Call ended**. Mentions match only @ mentions of the routine owner. **Any property changed**
also includes status and priority; overlapping selectors start only one run for
the same event. Bot-authored or delegated Macro changes do not retrigger
routines. Saved legacy selectors remain
editable but are no longer offered in the new-trigger menu.

A GitHub trigger reads **in All repositories** (or the repository, or **N
repositories**) on the routine's page; that token opens its panel. The panel
edits the preset's **GitHub events** and **Actions** (comma-separated names
GitHub sends, such as `workflow_run` and `completed`; empty means any), checks
**Repositories** from the owner's reachable list (none checked means all), and
**Also run for bots and apps** (off by default, so an agent acting through
Macro's app can't retrigger itself). Deliveries only reach owners whose
currently linked GitHub account installed the delivering installation, or whose
team did. While GitHub is disconnected the panel shows **Connect GitHub**
instead, as does the triggers section above the list whenever a GitHub
trigger is present, and an enabled GitHub routine can't be saved. The panel also has
**Only when the payload…** rows: a dotted field (`*` checks every list item, e.g.
`pull_request.labels.*.name`), a comparison (**is**, **is one of**, **is not one
of**, **matches** glob, **is set**, **is not set**) and a value. Every row must
pass before the run is queued. Steps that act on the triggering item can't run
on GitHub triggers, which have no Macro item.

Presets and **Any GitHub event** only receive events selected on the installed
GitHub App. Account linking alone does not enable delivery. The
[registration guide](../../crates/integrations/github/README.md) lists the reviewed
subscriptions and manual permission approval steps; changing its checked-in
specification does not change the live app. After adding subscriptions, verify
a controlled repository's delivery and matching routine history. Wildcard
routines can run more often, and manually redelivering a webhook from GitHub
can run a routine again.

Every activity trigger can take one
**Only if** check, a yes/no question about each event, such as **Is this email
an invoice or a receipt?** (**+ Filter** on the page, **Only run if AI says
yes** in the trigger panel). Before a run starts, the event's content (the email,
channel message, document, task, call, or GitHub delivery, read as the routine
owner) is checked against it, and events answered no are skipped. Saving a
condition fails with "trigger conditions are not enabled" while the
scheduled-action service has no
`TYPESAFE_API_KEY`.

A **New email received** trigger can also take an **Inbox** filter. When a
trigger can take both, **+ Filter** first asks which (**Inbox** or **AI
check**); once one is set, it opens the other directly. The Inbox panel checks
the owner's inboxes from the email links list (delegated ones read **Shared
with you**; at most 25); **Done** saves them and none checked means every
inbox. The row reads **Only** with the address, or **N inboxes**, and its ×
(**Watch every inbox**) clears it. An inbox picked and later disconnected
reads **A disconnected inbox** and stays listed so it can be unchecked; saving
a changed trigger that still picks it fails with "pick only inboxes you have
connected or that are shared with you". Changing the trigger to another event
drops its inboxes.

A routine can combine up to sixteen trigger groups: each schedule is a group,
and up to thirty-two activity filters share one event group; matching any
trigger runs it.

A routine's top bar uses the task breadcrumb layout: **Routines → routine name**
(after the routine's icon; its owner clicks the icon to change it, with
`enable-entity-appearance`) with its three-dot menu (**Duplicate**, **Share**, **Delete**)
right after the name, then the **Overview** / **Runs** tabs (Runs with a count),
and at the right the save state (**Saving…** / **Saved**; **Not saved** in red
when saving failed, or **Not saved: fix the routine** with the reason on hover
while an edit is invalid), **Run now** with its **Run options** menu.
On a phone the bar floats over the page in two rows, with no save state: the
breadcrumbs in a pill and **Run now**, then the tabs. Only those controls take
taps; a tap on the bar's empty space reaches the page under it.
Overview is the routine as a page:
its icon (the same one the top bar shows: the icon chosen for it in its colour,
else the icon of its first trigger, such as a clock for a schedule or an
envelope for email) on the tile its list card shows (`RoutineTile`: tinted by
its colour or its trigger's area, grey while off), an editable title, an editable description (**Add a description…**;
saves on blur or Enter, Escape discards, up to 1000 characters; a drafted
routine starts with the sentence it was drafted from, a template's with the
template's description), then a line with the **Enabled** switch (disabled
while a run is going or the routine can't run, with the reason in its tooltip
and, on touch, under the line), **Owned by**
and **Last run**, with **Compose with agent** at the right end of that line. Below are labelled sections, each on a raised surface:
**Trigger** (with **Next run** at its right) holds the trigger sentences above;
**Steps** (with the AI calls per run at its right) holds
the steps (a single **Ask AI** step for routines without other steps; it holds
the **Who** model or agent token and the instructions; a single-agent routine
written through the API with base instructions shows them above the step as
**Saved instructions that run first**); **Connections**, shown
when the routine has an **Ask AI** step or apps, lists its apps or **No
connections added** with **Add connection**; and **Runs & notifications** has
**Show runs in Home and Agents**, **Runs as** (the owner, whose access steps
and AI use) and, when the routine has a code step, **Act as me** (off by
default; when on, posts, emails and comments from code steps appear as written
by the owner, with no Agent badge; **Ask AI** steps stay the agent's). There is no details panel: next run sits beside **Trigger**, the
last run under the title, and a routine made from a template links to it there
(**From a template ↗**). The **Run options** menu
contains **Turn on** / **Turn off** and **Copy prompt**, which copies the
instructions of the first **Ask AI** step, including unsaved edits.

**Runs** has two panes. The list groups runs under **Today**, **Yesterday** and
dates; each row has a status icon (check, cross, dashed circle for skipped, minus
for a run that changed nothing), a title (the first thing the run did), the time
and a line with the rest, failures in red. Runs a trigger's condition skipped
read **Condition not met · 12% likely yes** or **Condition couldn’t be
checked**; consecutive skips collapse into one **N skipped by the condition**
row with **Show**. The newest run with steps is open on the right: its title,
time, outcome, how long it took and, for runs with code steps, **Code acted as
you** or **Code acted as the agent**, then a timeline with each AI decision and
its probability bar, each action with a check or a cross and its reason, and
**Open conversation** when the run had an agent session. Below 720px the list
shows alone and a run opens full width with a **Runs** back button. A run that
only ran its agent opens its session when clicked or on Enter; Shift opens it
in another split. **Back to routines** returns to the list in the same pane.

The apps chip in New routine (**Add apps**) and **Add connection** under
**Connections** on a routine's page open the app picker: search the Pipedream catalog and pick the apps the
routine's **Ask AI** step needs, on top of the agent's own. Each picked app
shows **Connected**, or **Not connected** with a **Connect** button that opens
Pipedream Connect, for the routine owner. Until every listed app is connected
the composer names the rest (**Connect Notion, which this routine requires.**)
and Overview does not save; the server rejects the save too. A run whose app
was disconnected later fails before a session opens, and the failed run in
**Runs** names the routine's apps ("This routine needs GitHub connected.
Connect it under Connections on the routine's page, then run it again.").
When the routine starts with its **Ask AI** step, **Run now**, the row menu's
**Run** and a routine card's **Run now** say the same under **Failed to start
run** (a card: **Could not run routine**); a routine whose code steps come
first says **Run started**, and only **Runs** has the reason. A routine whose
agent can't use apps is refused the same way, naming the apps to remove. A routine
with apps needs an **Ask AI** step ("Apps are for an Ask AI step. Add one, or
remove the apps."). Agents whose runtime opens its own sessions (macrod, other
external runtimes) cannot take routine apps.

**Disable routine** pauses immediately, including with invalid
unsaved edits. Resuming waits for valid settings to save. Settings autosave in
order without changing activation. **Run Now** waits for the latest valid edit
to save; it also works while paused. A failed save keeps the draft and offers
**Retry save**. If another editor changed the configuration, **Reload latest**
loads those settings before further edits. While running, configuration is locked; the routine can be paused
but cannot resume until the run ends. Completed one-offs remain visible with
their history and do not repeat.

Plans limit active routines: 10 on Free, 1,000 on Pro, 3,000 on Business, and
10,000 on Max (enterprise teams count as Max). A routine is active while it is
enabled and either watches events or has a next run; paused routines and
completed one-offs don't count. At the limit, creating, duplicating, or
activating a template with **Start enabled**, enabling a paused routine, or
giving a completed one-off a new time fails with **You've reached your plan's
limit of N active routines. Pause or delete a routine to activate another.** On
Free, Pro, and Business the **Upgrade your plan** paywall opens as well, with
that advice. Saving a routine paused always works. An owner over the limit after
a downgrade keeps their active routines but can't activate more until under it.

An `m-document-mention` with `blockName: "routine"`, the returned routine ID,
and the saved name renders as a clickable mention in an agent reply. Once the
routine is deleted the mention reads `Deleted` and clicking it shows a card
instead of opening the routine. Owners can mention their routines in channels
(see Routine templates); for anyone else the mention takes the shared
template's name and opens it, and reads `No Access` (or `Deleted`) when the
routine isn't shared.
Only the owner sees a routine's editor and can edit, enable, run, duplicate,
delete, or view run history; the server reads a routine only to its owner.
Anyone else who opens a routine link sees its template when the owner shared
one, and otherwise a message that it isn't shared.
Run conversations keep their own permissions.

### Routine templates

A routine runs as its owner, so it is shared as a template, never directly.
The three-dot menu's **Share** opens the standard Share dialog, **Share:
name**: a channel-or-people picker, an optional message, and **Share**, which
posts the routine mention; below it, **Anyone with the link** shows **Just me**
or **Shared** with the activation count, **Copy Link** (the routine's own URL),
and, once shared, **Stop sharing**, which hides the template while activated
routines keep running. Every Share and Copy Link first publishes a snapshot of
the saved routine. The owner's own mention and the schedules' time zone fill in
as whoever activates it; other references stay the same for everyone, and
re-sharing keeps the fills an earlier template set.

In a channel composer (including thread replies), the owner's routines appear
under **Routines** in the `@` menu. Picking one publishes its template the same
way, then inserts the mention, so everyone in the channel gets the template's
card, whose **View template** opens it as their own new routine. If publishing
fails, the mention is not inserted.

Opening a shared routine someone else owns opens the new routine page
(`/app/routines/<id>`, the same page as **New routine**) filled in from its
template for them. The author's mentions and person knobs name the viewer,
schedules run in the viewer's time zone, and every other value the author set
is filled in as it is; the viewer edits any field they want. A value that
can't be filled in for the viewer is required, and its field shows red: an
item knob naming something they can't open (emptied, with its dashed **+**
pick), the items an event trigger watches (**Choose …**), a task property
filter's projects they can't open, a once time already past, an Ask AI
step's agent that their own agent picker doesn't offer (emptied; its **Who**
picker shows red, listed as **Agent for step N**), and a mention in
the instructions of an item they can't open, which becomes a red **Missing
document** (or channel …) placeholder, named by kind only, that they replace
by mentioning one of theirs or delete. One of the author's items in
several places of the same kind (a knob, the instructions, the items a trigger
watches) is one value: listed once, and picking it in a knob or the trigger
fills the other places too. Above the trigger, **From author’s
template** says how many template values were inferred from their workspace
and how many require their attention, and lists those in red; once none do,
it offers **Create routine**. The same list, under **Fill in N values to
create it**, sits above the bottom **Create routine**, which stays disabled
until it is empty. Choosing a listed value scrolls to its field and flashes
it. Either Create creates the viewer's own routine with everything as filled
in, by activating the template, and opens it, with **From a template ↗**
under its title linking back; a placeholder is never posted. The browser
builds the viewer's draft from the template (`core/template-draft.ts`). The
draft is kept like a new routine's, so leaving
and coming back to the same template keeps the edits.

A channel message that mentions a shared routine shows a template card under
its text: name, author, description, triggers, activation count, and **View
template**, which opens the template as above; for the author it reads **Open
routine** and opens their routine. Mentions of routines that aren't shared show
no card.

**Runs** shows outcome, duration, and firing time. History loads fifty
rows at a time; **Load more runs** reveals older records. Accessible run rows
open the agent session created by that run. Selecting a model uses the same
Macro agent-session runtime as the new AI chat composer, with that model;
selecting an agent uses its runtime and default model or selected override.
Historical runs that created legacy chats still open those chats. Unavailable conversations
remain non-clickable. Macro event routines also support editing, history, and
activation.

MCP and Macro agent tools expose **CreateRoutine**, **ListRoutines**,
**ReadRoutine**, and **UpdateRoutine**. A configuration is a `name`, `triggers`
(`once` with a future RFC3339 `at`, `cron` with a six-field `expression` and IANA
`timezone`, or `event` with `events`, optional item `ids` and an optional yes/no
`condition`), `steps`, a JSON array encoded as a string, and `requiredApps`.
Step types are `code` (TypeScript against Macro's SDK, type-checked when saved,
run with the owner's access) and `agent` (`model`, or `agent.bot_id`
from **ListAgents**, plus `instructions`). Routine ownership comes from the authenticated caller, never a
model-supplied user ID. These tools can't state a new-email trigger's
inboxes: **ReadRoutine** returns such a routine without a `configuration`, with
`notEditableHere` saying why, and **UpdateRoutine** refuses to replace it; it is
edited on its page or through the SDK.

## Command menu (Ctrl+K)

Opens a dialog with a focused `Search...` textbox and bubble-style category radios
(All / Command / Agents / Files / Tasks / Projects / Channels / People). Type a name, press Enter to open
the top hit. The top hit is selected only when its names hold every typed word
(`meeting notes` in a chat title); a row the cache matched letter by letter, and
any text with a search operator (`type:task`, `from:me`, `type:doc frogs`), leave
**Search for** selected, so Enter searches. `#launch` lists channels named like
`launch`, from All or Channels. Also exposes commands: `Create`, `Change theme`,
`MCP setup`. Keys: Tab cycles category, Esc closes; clicking a category, the
selected one too, leaves focus in the field, so typing goes on there (arrow
keys on a focused category still move between categories); the menu opens on All again,
except that a category shortcut (`o` then a letter) opens it on its category; those category shortcuts stay keyboard-only and are not listed in the command menu (the `?` shortcut sheet still lists them). Esc, a click outside
and Cmd+K again (`CommandState.dismiss`) keep what was typed, with the
composer's draft (Search for included); the next opening on All shows it again
with its text selected (decided as it opens, `beginOpening`), so typing
replaces it, and a composer draft typed over starts afresh instead of keeping
its type and fields (`restoringDraft`). Choosing a row or finishing in the
composer (`close`) uses it up, as does closing while the composer sends; a
category shortcut, entity actions and a command scope open without it and
leave it for later. Enter and Shift+Enter
never add a line break to the field, rows or not. The category strip and
footer have transparent backgrounds.

With PostHog **enable-universal-input** enabled, typing at least **34 characters**
(word count does not matter; search operators such as `type:task` or
`assignee:me` don't count, as in phone Search, so an operator search stays a
search, including operators the rest of the search reads as words, such as
`from:` beside `type:doc`; a name the search doesn't know, such as `form:`,
counts) turns the menu into the shared Universal Input composer. The current
text and insertion point transfer to its rich input in the same header row, with
the same type size and padding. There is no additional title. The Macro logo hides
when the rich input wraps or contains multiple lines, then returns on one line;
its reserved space is removed so text uses the full input width. Classification and field
extraction run while typing continues. For example, “dinner with julia tomorrow
at 9:30pm” reveals an event; users can change the type and edit fields before acting.
Shorter edits keep the composer open; clearing the input returns to ordinary
Command K search. IME composition finishes before the transition. This applies to
ordinary search, including a selected category; nested command scopes, entity
actions, and the onboarding sandbox retain their existing behavior.
Before the composer opens, Shift+Enter opens the selected result in a new split
(the footer shows the hint when a split fits). In composer mode, Enter and
Shift+Enter insert a newline and Cmd/Ctrl+Enter performs the displayed
action; Tab moves through form controls. Escape closes the menu (or first leaves
active inline search navigation). Successful actions close the menu and open their
result when available; errors keep the form available for correction.
Dismissing Command K keeps an unsent draft for its next opening on All;
reloading discards it.

In `Change theme`, Up/Down previews the highlighted palette across the open app,
including channels and spreadsheets. Moving between rows preserves the original
palette for cancellation without briefly restoring it between previews. Esc
restores that palette (including unsaved edits); Enter commits the highlighted
theme. Browser and notification icons change only when a theme is committed.

With the local GraphQL cache enabled, Cmd+K and document/channel `@` mentions
search cached entities without waiting for a server search. A typed Cmd+K
search the cache leaves unanswered for two seconds, or fails, also asks the
search service for names (see Projects above). Background hydration
updates an already-open menu only when a bucket it uses changes. Email/body/tag-only
hydration must not reread History or the cached channel list; a newly hydrated note
refreshes History and matching menus, and a channel/DM refreshes channel consumers.
Ordinary query responses use the same bucket scoping. A Projects list response
changes only the `initiative` bucket, so it refreshes menus searching projects but
not History, channel lists, or unrelated active query pages. Renames, ownership/recency changes, and moves
between buckets must still appear without retyping in every affected view.
Older cache runtimes without bucket metadata, mutations, and identity resets
refresh conservatively. For an empty search, scroll toward the end (or use
Down); mentions offer **View all** for a category and then load more local pages.
The @ menu ranks loaded projects and cached document/task matches together
before choosing preview rows, with the same ranking on desktop and phone.
Names equal to the query rank first and names starting with it next; within
those groups task projects get a type boost, and viewed recency and shorter
names contribute. Empty-query browsing remains
recency-led; existing People preview slots and phone pinning remain. Name-match
tuning is shared with Cmd+K in `NAME_MATCH_RANKING` (`@core/util/freshSort`);
recency weights and type boosts live in `MENTION_RANKING_CONFIG` in the mention
menu's `utils/mention-ranking.ts`.
Broader entity matches remain reachable even when the local fuzzy matcher would
omit them. Personal contacts preserve their local exact/word-prefix/contains and
recent-first window order among equally good name matches. People you have a direct
message with lead every match at a word start, ahead of strangers whose whole name
equals the query, and an exact first name counts as an exact name: `@rhea` lists
the Rhea Okafor you message above accounts named just "Rhea" you never messaged; mixed menu scoring never
drops reverse-word matches. In menus, further pages of people are listed below the
earlier ones. Partial local contacts never trigger a remote suggestion search. To verify, type `@task` with a project named `Task planning`
and many recent tasks containing “task”: the project should appear in the first
preview rows and stay near the top in **View all**. Select it with Enter or a
phone tap and confirm a project mention is inserted.

Where list-aware contact reading is enabled, personal mention windows rank
teammates first, then interacted or invited contacts, then connected Gmail,
Outlook and IMAP inbox contacts. IMAP shares the inbox group in server search
and local picker priority.

Document, project and call discussion composers (including replies and edits)
use the same paged personal directory. Channel people remain participant-scoped,
and CRM discussions remain team-scoped; an empty or loading roster never opens
personal-directory search. Available agents are added to the current window or
scope with the existing rollout rules. Group mentions remain channel-only.
Within a scoped people list, an exact full-name or first-name match comes before
prefixes, literal contains matches, and scattered-letter matches. Recent interaction
history only orders people within those name tiers. Phones choose their two pinned
people after this ranking. To verify, search for a person's first name when that
person has no interaction history and other recently contacted participants match
only scattered letters: the named person must lead and be selected by Enter or tap.
People rows follow the assignee menus' rule (`@core/user/people-before-agents`)
with Macro lifted to the top: browsing lists Macro, then you, then other people,
then the other agents. While searching, Macro stays first while its name starts
with the query (`m`, `ma`, `mac`); otherwise, and for every other agent, an agent
is listed only when its name or handle holds the typed words, not just their
letters scattered, and never above a person whose name matches as well; bots get
no score boost. Channel and DM composers still list `@here` above Macro while
browsing. Phone rows keep that People order in the slots the blended ranking
gives people, so Macro is the first pinned row (after `@here` in a channel or DM).

Counts describe loaded results, not the full server corpus. Scans through
incomplete or already-visible cache hits are bounded per action; continue
navigating/scrolling, or narrow the query, to resume from the saved cursor.
A failed local refresh keeps displayed rows and their continuation available for
another pagination attempt. Quick Access merges the joined channels of the
channel directory with cached channels, so known channels remain searchable
outside its recent page; on a cold cache the directory fills as the channel
backfill runs. Cached metadata wins for duplicate channels while newer
viewed timestamps from either source are retained. Other uncached items should
appear after hydration without retyping. Cmd+K's
local search explicitly excludes email hits before limiting entity results;
email mentions keep their separate search-service path. Text search filters in
Turso and streams matches from only the requested buckets into a bounded ranker;
a document-only category must not read the email bucket. Searches do not retain
a full bucket in memory. Switching categories, renames, subtype moves, DM priority,
and stable tie ordering remain unchanged.

With CRM enabled, normal `@` menus include companies and contacts under
**Contacts & Companies** in documents, channels, discussions, and composers.
**People** contains only Macro users and groups. Contact search loads paged
GraphQL results from all accessible CRM-enabled teams, excludes hidden contacts
and companies, and
collapses duplicate full email addresses case-insensitively. The most recently
active visible team record represents each email. Picking a CRM contact inserts
a link to that original CRM record, even if a Macro user shares its email; it
does not invite or notify that email address. Assignee and other user-only
pickers continue to list Macro users only. Mobile keeps a single list, with
only Macro users and groups pinned ahead of ranked entity results.

The PostHog `disable-crm-contact-search` kill switch hides CRM contact results
and disables their searches in `@` menus, Cmd+K, and mobile name search.
Companies and Macro users remain searchable; existing contact mentions and
record pages are unaffected. Override locally with
`VITE_DISABLE_CRM_CONTACT_SEARCH=true`.

Typed Cmd+K **People** and **All** queries find known Macro users, including
teammates supplied by the contacts service, before their first DM and without a
CRM record or the CRM feature. Search by name or email. Selecting a person opens
their direct message; an existing one-to-one DM replaces the person row without
losing name/email matches, including DMs found by typed search beyond the recent
channel list. Group DMs stay separate, and the viewer is excluded
from person results. Empty queries keep the existing recency lists, with people
outside the team after the recent rows, before the command catalog that starts
at the first never-used command.
Verify a teammate with no DM or CRM record in both categories, including with
CRM disabled,
then verify that loading their DM produces one row and that Files/Channels do not
show that person. Also verify a typed match whose DM is absent from the recent
list: desktop and mobile should show one DM row, including after a same-email CRM
contact arrives, with its alias still searchable.

People outside the viewer's team (email and CRM contacts, Macro users on other
teams, and one-to-one DMs with them) list after the team's rows in Cmd+K and
mobile name search. Typed, they follow every row from the team that matches by
name: teammates, channels, documents and group DMs, even rows that only contain
the query. A row matches by name when every typed word is in its own name, or
runs across its words from the start of one (`userzero` for User Zero): a
person's names and addresses, the person in a one-to-one DM, a company's name
and domains, any other row's title.
The rest follow every name match, an outside person's included, the team's
first: rows only the server's content search found, and rows matched through
other text (a mail's sender, a channel's member addresses). Cmd+K, mobile name
search and the Search page's on-device rows (the menu, the channel directory
and the local cache alike) match a typed word only where it occurs whole or
runs across words from a word's start; its letters spread anywhere else match
nothing, so `acme` no longer lists a channel that only holds its letters apart.
Pickers and other lists still find a name holding a word's letters in order
(`@qtr` finds Quarterly plan). Before typing, outside people follow the team's recent rows, ahead of
the command catalog that ends the list. Among themselves they keep the usual
order, people the viewer messages first. Typing such a person's exact email
address, or a full name of two or more words, ranks them among the team's
results where someone never messaged would rank, even when the viewer messages
them. Verify with a team member and outside contacts sharing a first name, a
one-letter query, the empty **All** list, a full name a teammate and an
outside contact share, an outside email, a team document or channel whose name
starts with an outside person's first letters (it stays above them), and on a
phone that person's name typed whole and in part: their DM lists above mail
from them and mail that doesn't match by name.

The [desktop](media/command/deduplicated-person-desktop.png) and
[phone](media/command/deduplicated-person-mobile.png) captures show a sample
person whose DM appears only in typed searches. All and People each show one
row. Enter or tap selects that DM.

Browser examples: [desktop](media/command/teammate-desktop.png) and
[mobile](media/command/teammate-mobile.png), using a known-user fixture with no DM
or CRM record and an intercepted DM request. These captures used a bundle-only
guard for the unrelated disabled grouped-Soup startup crash in
`create-grouped-soup-live-query.ts`; unmodified app startup remains unverified.

With CRM enabled, Cmd+K **People** and a typed **All** query also find CRM contacts, using the same
accessible-team search, hidden-record exclusions, and full-email collapsing as
mentions. Cached contacts appear at once; the server search starts about 250 ms
after typing stops and pages 100 contacts at a time, so contacts beyond the first
500 cached records are found too. An empty query keeps People and All on their
usual recency lists without contacts. A contact whose email belongs to a Macro user
appears as that person instead, even when only the CRM name matched: their existing
direct message when you have one, otherwise the person, and selecting them opens a
direct message. Matching direct messages rank ahead of CRM contacts that match as
well, even when the conversation is old, and Macro users lead CRM contacts listed
next to them that match as well. Relevance and recency still order results within
each group.
Verify this in both People and All with a recent CRM contact and a matching DM last
viewed more than 30 days ago, including when server contacts arrive after the DM.

People you never messaged (not a teammate, no direct message), CRM contacts and
email-only correspondents included, rank after your own projects, channels,
documents, agents and commands and after the people you know, among names with
a word starting with what you typed, however exactly their name matches: typing
`lee` lists Jordan Lee, whom you message, above a stranger named Leela. Rows
that only contain the query mid-word follow, strangers last among them; people
outside your team come after all of these (see above). The People tab ranks the
same way over people only.
To verify on dev as gab@, type `macro` and `rand` in All: your `macro`-named
channels, companies, tasks and files, and the tasks and files with a word
starting with `rand`, list before the email-only accounts whose names start
with those letters; then type the first name of a teammate you DM and check
they lead the never-messaged accounts with the same first name.
Other contacts show their email and open the contact page; Enter and
click open in place, Shift+Enter in a new split. A server match that arrives after
typing takes the default selection from the Search for… row when it holds every
typed word, and hands it back when a weaker row takes its place first, unless the
person picked a row themselves. Global Search does not
list CRM contacts; Search for… from People still opens the Channels search. Verify
a contact outside the cached rows, an email-only query, rapid query changes (rows
from an earlier query must disappear unless they still match), scrolling or Down
past the last row to load more, and that Files/Tasks/Channels/Agents never show
contacts.

Cmd+K merges cached and locally available items, then the search service's rows
for a late cache that they don't already list (by ID), before applying recency
order.
An empty query prefers when an item was last viewed, falling back to its update
time; equal timestamps have a stable entity-type and ID order. Typed searches give
channels (including DMs) the same 3x boost as the main search view, with the menu's
additional 1.8x DM boost; relevance and viewed recency still order those results.
Relevance uses the same name-match ranking as the @ menu: names equal to the
query come first, then names starting with it, then other matches, and matches
that are spread out or start late in the name score lower. The channel and DM
boosts and recency order rows within each group. Verify that typing a project's
full name puts it above recently viewed documents, tasks, and channels that
only contain or start with those words. This shared ranking also applies to mobile name search.
Verify an older matching channel stays above recent CRM contacts and agent
sessions in All, and remains
findable in Channels while its cache entry is absent. Refreshing the cache or
reopening the menu with unchanged data must not reorder results or duplicate a
channel when its cache entry arrives. Hydration must also refresh ownership,
participants, and channel type when the name and timestamps are unchanged.

The `quick_access.search` trace includes `search.channel_index` attributes for
complete-list, cached-recent-page, and merged channel counts. `last_build_ms`
records the most recent shared channel-index build duration; that build can
precede the search and is not a child phase of the cache request.

Pending or failed Quick Access history, recently-viewed, skills, and cached-channel
lookups must not hide the app shell. Verify a cold lookup with Cmd/Ctrl+K: navigation
stays mounted and usable while the optional source loads or fails. Also hold the
skills discovery request (`/items/soup`, skill subtype) during startup: even a
paused or disabled discovery query must not suspend navigation or Home. Releasing
the request should populate skills without remounting the shell. The menu shows no
loading text: while entity rows are still loading, an empty list stays blank and
commands remain usable; a settled empty category shows **No results found**.
Background history or channel refetches alone must not blank a settled empty
category back to its loading state,
including when the active category does not use that source. Cache-update bursts
must let in-flight history, channel, and menu-search reads publish their results,
then catch up with one coalesced refresh. A change after a quiet interval
refreshes at once, and refreshes never start closer together than that
interval: 2 s for the channel index and menu searches (rebuilt for the whole
account), 250 ms for history. Verify
with cache reads slower than that throttle, starting from an empty cache:
entities appear without waiting for background updates to stop. Changing the query/category or closing
the menu still discards obsolete search results. A failed background
refresh retains available history/channel items and recently-viewed ordering.
Placeholder results also remain usable while replacement data loads. A normal
cache-worker handoff between tabs preserves backfill cursors and watermarks.
Hydration checkpoints belong to the stored cache generation: resetting or
recreating the database starts a full scan even when an old checkpoint survives
or the page missed the reset notification. Verify that clearing only the cache
database and reloading recovers older channels as well as recent ones. A reset
during hydration must also restart the scan. Per-lane full-refresh and Shared Mail
restart rules still apply.

## Keyboard model (from the in-app guide; verified partially)

- `Ctrl/Cmd+K` — jump to anything by name.
  Selecting a destination focuses its split or editor after the menu closes.
  Clicking through lists and moving Back/Forward leaves editor focus alone.
- `?` — the focused view's shortcuts, read from its registered keys (hidden
  navigation keys and `g` sequences included); `?` again closes it. Only the
  key opens it: the command menu does not list it, since run from there it
  would describe the menu. A view's `g` letters are listed under that view.
- `c` then `d`/`t`/`e`/`g`/`a` — create doc / task / email / channel / agent,
  with the create menu's search mode off (with it on, the letter types into the search).
  Single-letter shortcuts only work when no editor has focus; press `Escape` first.
- `/` — search everything, from every view including Email. `j`/`k` — move in
  lists. `e` — mark done.
  After opening a list item in the same split, `j`/`k` continue through the
  originating list; native detail paging can still load its next page. Check
  repeated list/detail transitions as well as group-header skipping. Returning
  to the list restores scrolling to the focused row; the unmounted list's
  virtualizer must not run while viewing details.
- `#` — move email to Trash, with an Undo toast. Works on the selected or focused
  rows in a mail list and on the thread open in an email detail or block. Email
  only; other entity types keep Delete/Backspace and do not answer `#`.
- `g` then a letter goes to a view, the same from every view (no view takes
  over an app-wide letter) and never while an editor or input has focus:
  `h` Home, `i` Notifications, `a` Agents, `e` Email on Signal, `s` Email on
  Sent, `f` Files, `d` Documents, `t` Tasks, `p` Projects (My projects), `r` Calendar, `c` Channels, `o`
  Customers, and with their flags `n` Recent, `y` Activity, `l` Calls, `v`
  Reviews, `x` External. A view may add letters the app doesn't use (`g g` jumps to the top
  of a list).
- In Email and Tasks search, `Escape` returns focus to the list and keeps the query.
  Use the search field's clear button to clear it.
- Splits: `` ` `` split, `Shift+Esc` maximize. `Shift+H`/`J`/`K`/`L` and
  `Shift+Arrow` move focus to the split on that side, by where the splits tile:
  to the one level with the focused split's centre (the upper or left one on a
  tie), or back to the split you came from when it borders that side; past the
  edge they wrap. In a list `Shift+Up`/`Down` extend the selection instead;
  sliders, the database grid, and the slide stage and rail keep `Shift+Arrow`.
- Desktop app only: `Ctrl/Cmd` with `+`, `-`, and `0` zoom the page and reset it,
  through the same stops a browser uses. The level persists across relaunches,
  and the commands appear in the command menu as Zoom in / Zoom out / Actual
  size. In a browser tab these stay the browser's own zoom.
- In any text surface: `@` mentions (bidirectional links), `#` tags, `/` block commands,
  `:` emoji. Clicking a rendered tag opens a Search split filtered to that tag.

Settings → Agents, its Cursor guide, and Machines render while their requests are pending.
A pending Cursor model catalog shows `Loading models…` beside a disabled model
picker; a failed catalog shows an inline error. The rest of settings stays usable.
Settings → Agents → Agents ends with **Coding sessions**: a **Default repository**
select saved per user on this device (see the AI chat guide), then per-user **Create
tasks** and **Open pull requests** switches, then **Auto-archive**: **When its
pull requests merge** and **When its machine session closes** switches. The
switches are off by default; each saves on toggle and reverts with a toast if the
save fails.

Home does not bind Delete or Backspace to deleting list items. These keys remain
available to the open editor (for example, clearing a selected spreadsheet range).
Use the item menu to delete an item from Home.

Home and Agents unsent composer storage follows the current account identity.
Before identity is available, it uses memory only and does not restore legacy
shared drafts or attachment projections. Logout
clears composer drafts and attachment projections, including legacy keys. When
checking Android draft recovery, verify the actual editor text after process
death; storage unit tests alone do not establish lifecycle recovery.

`C A` (Create → Agent) opens the Agents new-conversation page and focuses its
message input; `C Shift+A` requests a new split. It does not open a modal or
create a session before the user sends. Repeating it focuses the existing draft.

### Content already open

From Customers' Sales Calls, Sales Tasks, and Sales Notes tabs, open Calls through
the rail (or More) and confirm that the Calls list replaces CRM and remains
interactive. Repeat at phone width through the dock. Return to Customers and
confirm its selected tab resumes. On desktop, also open Calls in another split:
ordinary navigation reuses and focuses that split. Shift-click opens and focuses
a Calls split beside CRM without changing the CRM tab.

Splits navigate independently. The retired Preview Pair mode no longer creates
an adjacent viewer, redirects list navigation, or links split sizes and history.
Inline details in Home, Email, Tasks, Channels, and Drive use typed split-router
child routes; there is no competing view-local detail stack or persisted selected
ID. List filters, sidebar preferences, and focused-list state remain view-owned.
Split back/forward navigation skips entries whose entities are open elsewhere,
without moving focus or showing a toast. Those entries remain in history and
become reachable again after their owning view releases them. A direction is
unavailable when no reachable entries remain. Mobile swipe navigation reuses
an already-mounted conversation without losing the other pane.
History controls update when an inline detail claims or releases an entry,
including when the detail closes.
Resetting a split clears its previous history and starts at the default view;
after opening another item, Back returns to that default view.

Within one tab (or the whole layout when desktop tabs are off), entity content
can be open in only one split or inline preview/detail view at a time. Desktop
tabs each hold their own instance. Shell components may have duplicate splits
when `allowDuplicate` is enabled, or with `duplicateWhenRoom` when a new split
fits where it opens. The split header's Duplicate split copies
only shells: it is disabled while the split's route claims an entity, including
one shown inside a shell (a Mail thread, a task, a CRM record).
An Agents conversation route counts as the same entity as its agent or chat block.
Following a mention or notification reuses the existing split or inline detail,
activates its workspace, and navigates to any specified location without a toast.
Explicit entity selections from lists or Cmd+K also reuse the existing view, but
show the duplicate-content toast to explain the move. On desktop, a click or
Enter on a row in Notifications, Home, Mail, Drive or the Tasks view whose item
is open in another split leaves that split active with keyboard focus, though
the press focused the list first. A step that reaches such an item shows the
toast and leaves its own split active,
so the view keeps its keys: the arrows and `j`/`k` in the Notifications, Home,
Chat and Mail lists (Mail with its reading pane), stepping to the next or
previous thread from a Mail thread or task from the Tasks view (`j`/`k` or the
header's arrows), and moving on from a done. From an open thread or task,
the next step the same way moves past that item, as the lists' cursors do
(`use-list-detail-navigation.test.ts`). Back and Forward skip such entries, as
above.
A list whose detail cannot claim that entity keeps its previous selection and history.
Opening an entity already in a split focuses that split when activation is
requested; the sidebar's **Open in new split** also shows a **Content already open** toast.
Selecting an entity owned by another view from a detail view leaves the current
detail and navigation history unchanged, focuses the owning view, and shows a
**Content already open** toast. Close or navigate away
from the owning view before opening it elsewhere. The same rule applies to mouse
selection and detail breadcrumbs; a step keeps its own split active, as
above. Wide touch panes
use the same inline preview and detail routing as desktop, including the
Notifications feed. At 720px or less,
a tap opens the entity in the split; duplicate-content handling still applies.

Split-router ownership checks use the final redirected destination. Concurrent
opens of the same claimed resource wait for the first outstanding request rather
than creating duplicate panes. If pane-history navigation reaches content owned
by another pane, it focuses that owner without advancing the requesting pane's
history cursor. Restoring a saved layout preserves existing duplicate panes;
search-only updates within those panes do not collapse them.

## Entity menus

List rows (Search, Home, Email, Drive, Tasks, Recent, folders, Agents, Calls)
share one right-click menu, and the mobile long-press drawer shows the same
items. It offers an item only where its action works for the row's type:
Rename for documents, chats, folders, calls, agent sessions, and channels you
take part in (not DMs); Duplicate for
documents, chats, and folders; Move to folder for documents, chats, folders, and email you own (a folder is
one location shared by everyone, and its sharing passes to what it holds, so
only the owner moves an item; the server enforces the same);
Delete for email and owned documents, chats, folders, calls, agent sessions, and
routines. **Download** saves uploaded files (images, video, code, PowerPoint,
Photoshop, Illustrator, Figma, other uploads) and Word documents as `.docx`;
Markdown documents, canvases, native spreadsheets, and PDFs download from their
open view instead, since their download needs the loaded editor (a PDF's
includes its markup). Tasks add **Set status**, **Set priority**, and **Set assignee**,
which open the property editor like their shortcuts. For a property that holds
several values (assignees, tags), the editor shows "Loading …" and takes no pick
until that item's own values are read. If the read fails, an assignee list says
it couldn't be loaded; tags can still be edited, since the server merges tag
changes. While **Clear all** is the editor's first row, nothing is highlighted
until the arrow keys or the pointer pick a row, so Enter right after opening
clears nothing. Agent sessions add
**Archive** / **Unarchive** for their owner. Calls offer **Share**. Pull
requests offer **Open in new split**, **Copy GitHub Link**, **Open on GitHub**,
and **Copy Branch Name** when the head branch is stored. Rows inside a Drive
folder offer **Remove from folder**, as in a folder's own view. Channel message
rows have no **Copy ID**. Email rows and the email "…" menu offer **Sender →
Signal** for a sender in Noise and **Sender → Noise** for one in Signal, read
from the email itself (falling back to the view's tab); when neither says, as
for some Search rows or an email opened directly, both are offered, with
**Block Sender**. **Mark Done** (and `e`) works in Home, the triaged
Email tabs, and Search, where a marked row stays listed as done. On Home, and
in Email beside its reading pane, right-click **Mark Done** on the open item
moves the preview to the next item, like the `e` key. On any other row, a
swipe of another row, or `e` on a selection without the open item, it leaves
the preview where it is, returns the highlight and the start of a Shift
selection to the open item's row, keeps the selection unless it marked a
selected row, and its Undo doesn't move the preview. **Remind me** on another
row does the same. Undo of a done that moved on puts the highlight back on the
restored row once the list shows it again. Home's preview returns to the item
at once; Email's reading pane returns with the highlight, or at once when the
done came from the thread itself (its **Mark done** or `e` in the thread). List and detail menus
share **Mute notifications**, with permanent mute, timed presets, and **Custom…** for the existing snooze picker. Preset deadlines
align at the right edge. Muted items offer **Unmute notifications** instead;
there is no separate Snooze notifications menu row. Mobile menus drill into
the same choices with a Back row.

## Entity action dialogs

Rename and Delete use compact centered dialogs on desktop and the shared drawer
on mobile, with actions in a separated footer. One selected
item shows a compact name chip; multiple items show two chips and
`+N`, which expands single-line names for review.
Selected-item chips in action dialogs show the live item preview, and the
shared selection badge with the item's name while it loads; action command
menus use the badge. Chips cap each name at 192px and reveal truncated names
on hover. Overflow counts remain on one line.

Bulk Rename uses bubble tabs for Prepend, Append, Replace, and Total. It starts
with the first item’s name and shows one before/after example. Replace
shows only Find and Replace with fields; Total applies one name to all items.
The preview counts changed names.
Partial deletes keep the dialog open, report confirmed successes, and leave only
failed items selected for retry.
Cancel and Escape dismiss the dialog. Use Cancel when
reviewing dialogs against hosted data; confirmation performs real mutations.

With two or more rows selected, Share in the row context menu (long-press on
touch), `Share items` in the selection toolbar's `Actions` menu, or `Share
items` in the command menu opens `Share N items`. Touch devices have no command
menu, so there `Actions` does nothing; use the long-press menu. One item still
opens the full Share dialog. `Share N items` takes the Share dialog's place,
size, and form: an 800px card near the top of the window with the selected
items under its title, then the To row, the optional message, and Cancel and
Share. On phones (touch, under 640px wide) it is the Share drawer instead.
Phone-width rows have no select control, so to see the drawer, select and open
the share at tablet width and then narrow the window. In the drawer, the title
row ends in Share, the selected items sit under it, and the To box wraps its
chips, followed by `Send As Group Message`, an `Access:` row, and the message.
Focus starts in `To: Email or group`, which lists people and every channel and
group chat except DMs, whatever its size. Check typing there with thousands of
groups: the text keeps up with the keys, and the people already listed who
still match it stay listed until the contact read for it lands, while no other
person shows before then. With two or more people and no channel,
`Send As Group Message` is on and sends one group message; turned off, each
person gets their own message. The access selector at the end of the To row
(the `Access:` row on phones) sets the access level for items you own. It
starts at the lowest default among them: Edit for markdown documents, Comment
for PDFs, and View for anything else. A selection that includes a form or an
email thread offers no Comment level. Each recipient gets a message with the optional
text above the item chips, and the items also appear under the channel's
Attachments tab. Sharing sends real messages.

The first Share locks the form. If a message fails, the dialog stays open and
names what each recipient missed, such as `jacob did not get Q3 launch plan and
Pricing notes`. `Retry` (Cmd/Ctrl+Enter) repeats only what failed and reuses
the same message IDs, so no recipient gets a duplicate. `Close` after a partial
share also clears the selection, because someone already has the items. A share
to one channel ends with a `Shared with <channel>` toast and `View in channel`;
several recipients get `Shared with N recipients`. Finishing clears the
selection and returns focus to the row. `Cancel` keeps the selection. Before
the first Share, Escape cancels too, but not while focus is in the To field or
the message, as in the Share dialog; press Tab in the To field first. The phone
drawer has no Cancel or Close: dismissing it cancels, or finishes after a
partial share. Its title-row button reads Retry while something can be retried
and Done once nothing can.

Below the share form, a `Current access` card (a section further down the
drawer on phones) shows who already has the selected items you own and takes
access away from all of them at once. `People with access` lists every channel,
group, or person granted access directly, most widely shared first, each with
`All N items` or `X of N items`, its level (`Mixed access` when it differs),
and Remove, which removes that recipient from every selected item that has it.
`General access` shows link sharing (`Off on all 3 items`, `Anyone with the
link · 2 of 3 items`) and team access, each with a Turn off button while any
item has it on. A folder's link shows only while it is on, since its own
Share dialog doesn't offer one; an email thread's link isn't read. Turning off
a document's link also removes everyone added to it directly when the change
runs, as the document's own Share dialog does, so on a document Turn off link
sharing asks first (`Keep link sharing` or `Turn off link sharing`), names how
many people on how many items it removes now, and says anyone added before it
runs goes too. Just before turning a document's link off, the card reads its
people again; if that read finds anyone added since the card read them, it
leaves that document as is and says so. Someone added after that read is still
removed, as the confirmation says. `Restrict access` asks to confirm (`Keep access`
or `Restrict N items`), then removes everyone and turns off link and team
sharing; access through a folder that isn't selected stays. It waits while
channel names load, and its confirmation counts conversations whose names
couldn't be loaded. Taking access away from a folder also takes away the
access it gave to everything in the folder, and a note says so when a
selected folder is shared with anyone or the team. Items you don't own, and items whose access could not be read (or
read again), are named in a note and left out of every change, Try again
included. The card reads the items' access again when it opens, and its
actions wait while access is being read. A channel whose name couldn't be read
has no Remove; Restrict removes it. A change ends in one line such as `Removed
general from 2 items.`, or names the items it couldn't finish changing with
`Try again`, which retries only what those items still have of the first
change. Turning off a document's link still removes everyone added to it
directly, so when people were added since, Try again asks first. Try again
also reads again the items it couldn't, so the next one can include them. The writes
are the ones an item's own Share dialog makes, so that dialog shows the change
at once.
Once anything has changed, even in part, Cancel reads Close; Share, Close and
Escape wait while a change is being sent.
On short windows the card scrolls inside itself. Removing access is real; use
items you created for the check.

Email snoozing uses a command menu with quick or typed times, **If no reply** /
**Regardless**, and **Remove reminder**. Saving waits for confirmation and shows
retry errors inline. See [Email reminders](reminders.md).

Action dialogs share `ActionDialogShell` presentation slots: the same capped selection badges for single and multiple items, compact heading and copy, prominent fields, and an attached footer. Rename, delete, and shared confirmations use this layout. Bulk rename keeps bubble tabs and one first-item preview.

The Move to folder picker is a command menu, like Snooze, over the same folders as Drive's sidebar, shown as a tree: **My Drive** with the folders you own, then **Shared folders**. It opens on the items' folder, marked **Current**, with that folder and any folder open in a split revealed. A moved folder shows **Being moved**; it and everything under it stay visible but can't be chosen. **My Drive** itself is a destination and takes items out of their folders. Focus stays in the search field: ↑ ↓ choose a row, → opens or steps in, ← closes or steps out, Home and End jump, Enter moves, and Esc cancels; a click chooses a row, a double-click moves there. **New folder** in the footer names a folder inline inside the chosen folder you own (else in My Drive) and chooses it. Typing switches to a flat list ranked like Cmd+K, each folder with its parent path, plus **New folder “name”** (in My Drive) unless a folder has that name. Phones show the same picker in the drawer.

### Dragging rows into a folder

On desktop, a split showing a folder (Drive's folder route or a folder split) accepts rows dragged from another split and moves them with the same mutation as the picker. Dragging a selected row carries the whole selection, the drag card counts it, and a successful move clears that selection; a failed one keeps it for a retry. Dragging an unselected row carries only that row. The pane shows **Move N items to this folder** only when the drop would work: every row passes Move to folder's owner and type rules, at least one row isn't already there, no folder would land inside itself, the row didn't start in that split, and Alt isn't held, since that marks the drag as a copy. The header still offers **Open in this split**. Other drop targets (composers, documents, canvases) still take only the grabbed row.

Folders in Drive's sidebar take the same drops, outlined while hovered, including rows from the list beside them in the same split. So do folder rows in Drive's lists and in a folder's own list; a row takes the drop ahead of the pane around it, so a drop lands in the row's folder, not the one the pane shows. Held at the sidebar's edge, a drag scrolls a long folder tree. The drag card sits beside the pointer so a narrow target stays visible. Drive's root row takes rows that sit in a folder and moves them back to the root, with **Remove from folder**'s toasts.

A move to **My Drive** ends in a plain **Moved to My Drive** toast. Every other move, from the picker or a drop, ends in a **Moved to folder** or **Moved N items** toast with primary **Open** and, on desktop with room for another split, secondary **Open split** to its left. Desktop shows a close icon instead of Dismiss. Either navigation action dismisses the toast and shows the folder on Drive's route; if a split already lists that folder, it focuses that split instead of opening a second copy. A split with an item open inside the folder doesn't count, because the folder's list isn't visible there. Touch devices have no splits, so they show only **Open** and retain swipe dismissal.

### Native update-required dialog

When newer frontend JS requires a newer native app, the mobile shell offers
**Update app** and **OK**. It opens once per launch, either when the bundle
updater reports a native floor, or when the OTA bundle finds the app lacks a
GraphQL cache command (`graphql_cache_init_with_schema` or
`graphql_cache_inspect_mutations`); the cache case explains what needs the
update and the app runs uncached until then. Update app uses the native opener; Android targets the
HTTPS Play listing for `com.macro.workspace.mobile`, allowing a browser when the Store app
is absent. An opener failure displays an inline error and the dialog stays
dismissible. A missing listing is handled in the external store/browser: return
to Macro, dismiss, and retry later. Task 07 verifies the live listing.

Universal Input observability uses one draft trace, timed classification/extraction
and submission spans, and events for queue wait, predictions, readiness and edits. Inspect `input.outcome`, safe failure
categories and provider fallback spans in Tempo. Never include draft contents
or field values in telemetry. Browser tracing requires its existing OTEL flag.

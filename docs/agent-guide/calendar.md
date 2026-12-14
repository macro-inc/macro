# Calendar

## Calendar — `/app/calendar/<month-or-week-or-day-or-3days-or-agenda>`

The top of the Calendar sidebar holds the Calendar `TutorialSidebarItem` (from `features/video-tutorials`) once that video is in its catalog; touch devices show no tutorials.

Microsoft calendars use the same editor and calendar views after calendar consent.
Conference choices follow the selected calendar's capabilities: Microsoft Teams
where supported and Google Meet for Google calendars. Selecting a calendar that
cannot create a requested conference shows an error until the request is resolved;
editing an existing meeting preserves its conference. Email reminders are sent to
the connected calendar mailbox. Outlook out-of-office automatic replies show an
uncertainty notice if a provider response cannot be confirmed; a reconnect must
not resend an already attempted automatic reply.

Google Meet joins from event details, the app rail's upcoming-events list, and calendar
search use the displayed occurrence's connected calendar email as `authuser` when
that account is known. Existing parameters such as `hs` are preserved. Copied call
links keep their original URL so they can be shared with other attendees. Verify
desktop and mobile Join with work and personal Google accounts signed in; a work
calendar should open Meet with the work account. Search results without loaded
calendar account metadata and other conferencing providers keep their original URL.

## Navigate and browse

- Open `/app/calendar/day`, `/3days`, `/week`, `/month`, or `/agenda`.
  Without a period, Calendar restores the last choice; new sessions default to
  Day on phones and Week on desktop. Event links preserve occurrence identity.
- Desktop has one navigation-first row: previous/next, Today, and the title on
  the left; view tabs/menu and New on the right. Booking links live in the sidebar.
  Search occupies no lane while its feature flag is off.
- Phone header islands open navigation, month selection, Today, and Search.
  The drawer lists views, account calendars, booking links, and Settings.
- Account/calendar checkboxes control visibility, not availability. A
  calendar's swatch sets its color for the person's account. Google calendars
  map classic `calendarList.backgroundColor` values to Google Calendar's modern
  palette while keeping custom hexes, and an event's own Google `colorId`
  (including single-occurrence overrides) colors the event ahead of both its
  calendar color and the viewer's picked calendar color: on the grid, in its
  details, and in the swatch beside its title in the editor. Settings and Busy
  calendars use separate pages.
- Desktop trackpads and phone swipes use the same native horizontal scroll track.
  Seven stable, fully laid-out frames recycle during movement, and the month/year
  heading follows the viewport centre. Phone snap stops are one page. If a fast
  fling crosses the mounted frames, the slots follow the physical scroll position.
  The pager leaves the native offset alone through contact and momentum.
  Desktop wheel and mouse gestures that stop between pages align to the nearest
  page only after motion is quiet; phone swipes retain native mandatory snapping.
  Day, Week, and Month leave vertical wheel/trackpad input on the live grid,
  including small horizontal noise and momentum. Horizontal wheel paging waits
  for a direction-lock threshold rather than claiming the first noisy event.
- Button and keyboard commands switch immediately when idle, with a 140ms
  slide/fade. During touch motion, track alignment waits until the gesture
  ends. Rapid presses replace the previous animation and
  reduced motion skips it. Each recycled slot owns exactly one real grid; date
  changes retarget its existing FullCalendar instance, and changing view type
  replaces that engine once. There is no projected grid or separate live layer.
  Cold event loads keep the real grid and dates visible, with placeholders inside
  its cells. Adjacent periods stay prefetched. Event drag/resize locks horizontal paging.
  `j`/`n` and Right page forward; `k`/`p` and Left page backward. Focused
  date grids, text fields, menus, and other arrow-key widgets keep their keys.
- Resizing preserves the period and last visible hour. One fixed phone time column
  sits beside the pager; hour labels retain their geometry during horizontal motion.
  The current-time marker starts at the boundary between that column and the days.
  Midnight and the current-time label remain readable: an hour label the
  current-time label would overlap (10am just before and after 10) is hidden
  until the time moves clear of it, in Day, 3-day and Week.
- Phone Week reserves two all-day rows even when empty; extra events use the existing
  `+N` overflow. Phone 3-day uses 64px hours (32px half-hour slots); Day and Week
  retain their existing hour spacing, and desktop is unchanged.
- Reduced motion removes nonessential transitions without changing destinations.
- Date navigation never waits for occurrence data: header controls, Today, date
  pickers, links, search results, and swipes show the destination grid with the existing
  loading skeleton immediately. Phone Month skeletons appear in its visible card.
  Query failures appear inside the destination with Retry. Event links with no date
  still resolve their locator first; selecting the precise occurrence waits for its chip.
  A wide Agenda locator first shows its range start, then moves to the resolved
  occurrence's day so the target row enters the mounted windows.

## Cached saves

With the calendar cache, `Create event` and `Save` close the composer as soon as
the write is saved locally and queued (as property saves do), before the provider
answers; the event is already on the grid under a local id. The create puts that
copy on every week whose dates hold it as the queue takes the create, without
waiting for the cache to read the week again (`calendar.create_event` records
how many as `calendar.create.shown_viewports`). The create reads no calendar
list first: the composer hands it the calendar it shows. A create given only a
calendar id builds its local copy from the id, coloured once the list names that
calendar; one made before the composer had a list carries no calendar, in the
default colour, until the server's copy lands (with the cache, the cache's own
ranges leave such a copy out, so only the weeks open at the time show it).
Its details open while the reply is on its way and move to the server's copy
the create's answer carries as soon as it arrives, before the grid's own reads
draw it; only then does the URL name the event, and the new chip stays selected
until the grid replaces it. A local copy, new or moved, shows no
`Original time` line: the server keeps a time zone on the event, never on its
occurrences. A refused save shows
`Failed to create event` or `Failed to update event` afterwards, and a refused
create leaves the grid. A save, move or Add guests refused because the event or
occurrence was deleted or cancelled elsewhere shows only `This event was deleted
or cancelled.` An edit that adds a new Macro call still waits for the
call to be linked. Over REST the composer closes when the provider answers,
without waiting for the week to be read again; a create sent before the cache
has answered a read still shows the same local copy at once, and the copy takes
the provider's id as the provider answers, so a delete or move made on it
before the week is read again addresses the provider's event. While a create
is out, by either path, its chip cannot be dragged or resized; it can be once
the create lands with its server id, normally as it is answered. A queued
create answered without its event lands only once the cache can be read.

Press an editable chip or a resize handle and refresh the grid before moving.
The chip stays in place through the gesture. On release, the grid applies the
latest events and saves the new time once. If the occurrence disappeared,
the grid discards the change and shows the failure message. Escape or losing
window focus during a drag releases incoming updates and cancels the change.

A moved event keeps its id, but its occurrence is keyed by its start, so the
server's answer to a drag or a time edit that changes the start replaces the
occurrence. Details opened on it stay open while the move is answered, then
follow the occurrence the answer names to its chip, and the URL drops a link's
locator for the old one. A resize, and a one-occurrence move of a series, keep
the key. When the answer cannot say
which occurrence replaced the moved one (a queued move), or another tab or
device moved the event, details opened from the grid on a standalone event
follow it to its new chip when the page has exactly one occurrence of it, and
leave the event's notifications as they were; only a landing the answer names
marks the event read. Following any of these keeps the card or drawer the same
element, so an open delete confirmation and the keyboard in it stay. They close as the old occurrence leaves the grid for a
series (a whole series moved, or an event that became a series elsewhere), an
event with more than one occurrence on the page, a teammate's card, and a move
onto a hidden calendar or out of the dates shown. Details opened from a list
are left to it: Agenda closes them as the moved event's row leaves it, and the
Calls view's Upcoming list keeps them on the event as it was.

If a permission change retires a successful create response, the composer uses
the preserved server identity. If that identity cannot be read yet, it closes
and refreshes the calendar without opening the event or offering a duplicate
creation. The universal input reports **Event created** without an Open action.
An event whose server identity the cache could not tell, as while the cache is
paused, keeps refusing edits ("This event is still being created") until the
cache serves again; then it moves to the server's id.

## Month and Agenda

Week starts on Sunday or Monday consistently in the mini calendar, main grids,
and Agenda ranges. Weekday headers use the calendar's date formatter so local
time zones do not shift the labels relative to the dates and event columns.

Desktop Month budgets event rows per day, so a busy neighbor cannot force a
more-link into a day whose events fit. Resizing the calendar pane and changing
between five- and six-week months recompute capacity, including during paging.
Phone Month uses equal-height week rows above the bottom controls. All-day and
multi-day spans precede stacked timed entries. Every pill is one fixed-height line
with a truncated title and no time. Weekday headings use the next type-scale step
(`xs`) in their fixed columns. Adjacent-month dates are muted, but events remain
readable. The final fitting row becomes `+N` when events overflow. Tap a day/count
for its complete event sheet; select an event for details or Add for a new event.
The sheet date is a plain title, not a Day-view button. Choose Day in the navigation
drawer to switch views. Event times remain visible in muted semantic text on the
sheet's opaque menu surface, with primary-ink titles and full-strength calendar dots.
Dots use the same effective event/calendar colour as grid pills and desktop popups,
without a muted outline or opacity reduction.
Phone Month uses compact 20px chips at a 21px row pitch and the smallest
existing text token; the same measurements determine per-day overflow. Phone
Week uses smaller event titles and inner padding without changing its hit areas.

Agenda lists events chronologically with sticky headings and all-day events first.
Arrows move one week; scrolling loads older/newer windows within supported dates.
Loading shows shared date-heading and event-row skeletons with the same time
gutter and row heights on desktop and phone. Errors, empty days, and unavailable
dates remain distinct. Confirmed empty neighbors share a range heading, except
Today. Date navigation anchors that heading.
Late data and prepends preserve the visible day; equal-height event moves remain
an anchoring limit. Rows open details; RSVP lives in details.
Back from Search or Settings restores date and scroll position, including midnight.

Upcoming events retains the main sidebar's chronological event rows and actions,
including meetings in progress, rather than a separate unanswered-invitation list.

## Date pickers and shortcuts

- Desktop headings and the mini calendar share the month/year picker. Month picks
  navigate the host; mini picks change only the mini.
- The year control switches grids. Arrows and PageUp/PageDown browse;
  Shift+PageUp/PageDown moves ten years in month mode. Enter selects a year.
  Today and T reset browsing without navigating.
- Y opens Go to date, a native segmented date field. Enter submits a complete
  valid date. G H and G I remain app navigation. Escape leaves years first,
  or closes directly from Go to date and restores trigger focus.
- Phone month/year wheels apply without dismissing. Months loop independently.
  Today navigates and closes. Back, scrim, or downward swipe dismisses.
  The phone month island and its wheels name the desktop title's month: the
  month of the date the calendar is on, not a week's first day. With weekends
  hidden, a Day, 3 days or Week page on a weekend takes the nearest day it
  shows instead. A month chosen on desktop or the wheels whose day is a hidden
  weekend in a week showing only the next or previous month moves to that
  month's nearest weekday.
  Week navigation preserves that date's week of the month.
- The app's Settings shortcut remains available from desktop composer text fields.
- Pointer and touch focus do not add calendar, composer, or sheet focus rings.
  Keyboard focus remains visible through the component's standard `focus-visible`
  treatment; selected events and dates keep their selection state.
- Opening event details from the keyboard (Enter or Space on an event chip,
  agenda row, Upcoming events or Upcoming time off row, or a phone Month day's
  event row, floating or docked) moves focus to the labelled details card so
  Tab reaches its controls immediately; mouse clicks and programmatic aims leave
  focus where it is. Escape and Close return focus to the chip or row that
  opened the card (for a time off row, the absence's grid chip when the team
  overlay draws it).
  Shift+Tab from the card's start returns to the event, and Tab past its end
  goes on to what follows the event; the card stays open. The floating event
  composer keeps the same Tab order around what opened it.
- The phone Month day sheet gives the day button focus back only when it is
  dismissed, not when it gives way to an event's details, the composer or a task.
  An event opened from outside the grid (Search, a notification, a link) opens
  its details on its day without the day sheet.
- The event composer focuses its title on open, or itself when the title is
  read-only (a guest's copy).
- Closing the event composer with Escape, Cancel, or Close returns focus to the
  control that opened it (the New button, the calendar grid, or the edited event
  chip), on a phone too; a composer started from a phone Month day's Create
  event, or an event edited from that day, returns it to the day button.

## Create, edit, and pin

Desktop creation/editing uses one floating composer. Pinning moves the same draft
into the left sidebar. The agent tool shares desktop fields and footer, while its
review/apply actions and phone composition remain separate.
The legacy split route opens the active composer; old forms remain unwired references.
Floating composers and event details use the same glass rim and elevation as
menus, with Layer depth 3 inside their portal. Pinned variants stay flat with a
sidebar boundary edge. Desktop tool drafts share the menu surface; phone sheets
keep their native glass and inline phone drafts keep their Card frame.
The floating composer flips and shifts within the visible calendar pane with
16px collision padding. Narrow splits cap its width and height to that pane;
content scrolls inside the editor rather than clipping beyond either edge.
While a desktop persistent prompt (such as **Enable notifications** or **Update
your time zone?**) shows in the bottom-right corner and overlaps the calendar
pane, the calendar grid and agenda end 12px above the prompt so no cells or drop
targets sit under it, and floating composers and event details cap their bottom
clearance 16px above it; answering or dismissing the prompt restores the full
height.
The desktop header sizes to its controls. The body uses the F3 476px layout with
spacing between rows and no dividers. Only the rounded value column fills on hover;
icons and surrounding whitespace do not light up. Placeholders have no fill, border,
or pill at rest. Inputs use a neutral filled focus cue; rows keep keyboard focus rings.

Drag an empty header toward the sidebar target to pin, or away to float. Editing
pinned details keeps the composer pinned. Controls do not start drags. Escape,
cancelled pointers, and lost focus cancel dragging. Floating cards move up to fit;
only oversized content scrolls. Narrow containers hide pin actions and float a
requested pin without losing the draft; widening restores the dock. Closing,
navigation, and replacement confirm dirty-draft discard.
Pinned event identity is captured with the split history entry and restored
when its matching occurrence loads. Loading, filtering, and ordinary navigation
do not discard pin intent; explicit unpin or confirmed disappearance clears it.

Creation uses session-local summary groups for dates/repeat, guests, and calendar
metadata. Opening replaces the summary in place; groups stay open until the composer
closes and several may remain open. Add guests opens its picker immediately, focuses
search, and shows suggestions. A guest's remove action appears on hover/focus and
always on touch; the organizer cannot be removed.
The picker is the task assignee picker (`EditorPopover`, mounted only while open)
and never offers the organizer. Closed summaries read the same text on desktop and
phone (`rows/composer-summary-text.ts`). On a guest's copy, every row the organizer
owns, including the date, renders dimmed and inert; guests and calendar settings
stay live when the guest policy allows them. While an edit saves, every row dims.
On desktop the open calendar group shows calendar, reminder, visibility, and busy as
menus with a caret across the value column, lined up with the fields above, with no
fill until hovered, pressed, open, or focused from the keyboard; the phone shows
them as full-width rows. On desktop every row's icon sits in its own column, outside
the control and its fill. On a guest's copy, Guests lists the organizer, every guest
and the viewer with their responses, under one short line when the viewer can't
change the list (`Only the organizer can invite guests.` or `Guest list hidden`).

The title starts focused with Add title, wraps up to three lines, and then scrolls.
Enter and Cmd/Ctrl+Enter save. Text remains one logical line when submitted.
Description and Location are plain rows at rest, including existing values. Pressing
one mounts a filled, slightly rounded editor at the same text inset. Location remains
one line; Description displays its full wrapped text at rest and focuses the editor
at the end. Outside press or Escape leaves editing; empty content restores the
placeholder. Neither row has an x or a close control. Portalled mention/link menus
belong to the editor and do not count as an outside press.

The date group contains the shared All day switch, Time zone, and Repeat, without
Duration or More/Fewer. All day hides clocks and Time zone and restores the last
clocks when switched off. Guest permissions use one checkmarked menu on desktop and
inline checkboxes on phone. Show permissions only when guests exist. The description
placeholder advertises the shared @mention syntax.
For recurring edits, Save opens exactly two translated choices: Apply to this event
or Apply to all events. Enter on Save or in a single-line form field opens the
menu; arrow keys and Enter select and save.
Following-event updates are not supported by the current API. Cancelling the menu does not save or change scope.
Eligible invitation forwarding appears as a labelled icon button on the left.
Descriptions grow without an editor height cap and scroll with the composer body.
At rest, description links and document mentions open their targets; other text opens
the editor. Location remains plain text in the composer. Empty titles can be saved;
the grid shows (No title). The agent draft and preview share equal columns once their
container reaches 48rem; below that width they stack. Invalid preview drafts show
date/range/zone or calendar/conference feedback; other rendering failures show preview unavailable.

Date/time edits update one transient grid block for the current composer, without
saving or mutating cached occurrences. Editing a date outside the displayed period
moves the calendar to that period; later manual paging keeps the chosen period.
The floating composer follows the new chip even after a settled manual drag, with
a short position transition; reduced motion and active header dragging skip it.
View changes remeasure the replacement chip without remounting the editor.
Closing discards the projection; saving keeps the existing queued-create/update path.

New drafts default to the next half hour for thirty minutes. Supplied ranges stay
intact. Start changes preserve duration, measured in the composer's zone, so a
daylight-saving change only the device has never stretches or shrinks a moved
event; end changes change duration and an end before
the start shows the range error, while typed end times before the start within a
day roll onto the next day (on and off the quarter-hour grid). Type clock values,
use arrows to step, and Enter/Tab to commit (Tab commits before focus moves so
hiding the end-date pill keeps focus in the form). Bare hours pick the meridiem
that fits: the first match after the start for end times, the current start's
half of the day for start times, and noon for `12` from 6:00 am onward (midnight
in early-morning hours). Invalid blur or Escape restores the prior value. Field menus
consume Escape before the composer closes.
A single grid click creates a fifteen-minute timed selection; a drag keeps its chosen
length. Desktop and phone clock fields accept typing or quarter-hour list selection.
The date summary uses locale-formatted times and always names the time zone beneath
its date while timed. Calendar-default reminders follow calendar changes until edited;
Custom opens an inline number and minutes/hours/days control, and Enter adds the offset.

The call row keeps its summary in place. With no chosen call, it shows a camera
and Add meeting link on one line. A chosen Macro call, Google Meet, or Microsoft
Teams shows the official provider logo, name, and an inert host stub until saved.
Saved links offer Copy while editing. Desktop opens a shared dropdown menu;
phone expands neutral choices inside the grouped card. Neither uses a chevron.
The choices are the selected account's provider, Macro when enabled, and No meeting
link. Pasted third-party URLs are not detected or offered as calls.

Event details show the same provider summary with Copy and Join, including for
guests. The row and Join open a new tab; Join uses primary emphasis only from ten
minutes before start through the end. The row is a pointer shortcut: Tab stops at
Copy and Join only. Copy uses the shared temporary check and Copied tooltip, not
a toast.

Call preferences are scoped to both the signed-in user and connected calendar
account, including No meeting link. A new account starts with no call selected.
Explicit event choices win. Switching accounts maps Meet to Teams and vice versa,
retains Macro where enabled, or uses the new account's supported remembered choice.
Changing a type affects the draft only until Save. A confirmed Macro-call creation
failure saves the event without a link and offers a separate Retry action. Generic
provider rejections retain the original request and report failure; they do not
trigger another create or remove the chosen call. Updating one occurrence never
reschedules a Macro meeting shared by the recurring series.

Edits currently use the safe waiting fallback: the composer stays open with a spinner
until its writes finish; failures retain the draft and show an inline error. The current
update API cannot suppress guest-update emails, so no misleading Don't send action
is shown. A refused queued create reopens its captured draft while the originating
calendar remains mounted. After leaving that view, the failure toast offers Reopen,
which returns to Calendar with the draft and inline error in local navigation state;
draft content never enters URL parameters.

## Phone composer

One sheet owns the header, scroll body, and fixed footer. Its order is title,
creation kind, date summary, description, guests, call, location, and calendar summary.
Date, guest, and calendar groups stay expanded for the current composer session.
Opening a date or calendar summary transfers keyboard focus to its first enabled
control. Both date endpoints remain available, including on same-day events.
The compact title overlays scrolling without shifting
content. Title Enter saves without inserting a line. Description and Location use
the same plain-rest/filled-edit states as desktop and have no removal affordance.
Description shows all its text at rest; its editor retains markdown-lite shortcuts.
Drawer input focus leaves already visible fields and pinned chrome in place.
When the keyboard covers a field, only the drawer's scroll body moves enough to
reveal that field; switching fields during keyboard opening targets the latest one.

Dates and short fixed menus expand inline. Longer/searchable menus use pages in
the same sheet, never stacked drawers. Custom repeat stages edits: Done applies,
Back discards. The guest picker toggles checked selections immediately and remains
open until dismissal; Enter/comma adds a typed address and pasting adds multiple
addresses. Selected people appear above suggestions, and the open group shows one
row per guest below the selector. The organizer stays first and cannot be removed.
Rows show an avatar, name, adjacent busy indicator, and an RSVP mark only on saved
events. Desktop hover/focus swaps RSVP for remove; phone removal uses the picker.
Availability marks only reported team conflicts; unsupported guests and failed reads remain unknown.
Guest permissions appear as inline checkboxes once guests are present; desktop
uses one multi-select field with checkmarked menu choices.
The call field keeps its summary visible while neutral choices expand below it
inside the same grouped card, without a chevron or hairline dividers. Provider logos
replace the camera. Leading icons align with the first line; actions stay centered.

Time fields accept typed values such as `3p`, `15:30`, `3:15pm`, and bare hours
(inferring the current half of the day for starts, noon for `12` in daytime, and
the first match after start for ends), with quarter-hour suggestions; Enter or
blur commits and invalid text reverts. Start changes preserve duration, and
typed end times earlier than the start within a day roll onto the next day (on
and off the quarter-hour grid). The shared All day switch hides
clocks/Time zone and restores times when switched off. Only one picker remains open.
Recurring phone edits use the same Save-button scope menu; eligible forwarding sits
to its left in the fixed footer.
Agent drafts share the all-day control and field surfaces; they create events,
so recurring edit scope and invitation forwarding do not apply to their flow.

Day-slot creation opens a low non-modal sheet with an unsaved grid draft. Resizing
updates form times without clearing other edits; form time/zone changes update the
draft. Outside taps dismiss except during its gesture. Closing removes the draft;
saving creates one event. New-menu creation uses the full-height modal sheet.

## Metadata and verification

Visibility offers Calendar default, Public, and Private. Synced confidential events
show Private without rewriting untouched values. Single-occurrence visibility stays
unavailable. Busy/Free and explicit time-zone edits reach save and conference
replacement. A new zone reinterprets wall-clock fields; nonexistent DST times error.
The form reads those fields, and writes a custom repeat's end date, in the
composer's zone, not the device's: a time only the device's zone skips saves,
and the series ends at the end of its last day in the event's zone.
Untouched metadata and RRULE fields survive. Calendar clocks follow the chosen
format; generic controls retain their host/locale preference. Agent tools offer
one proposed time without unsupported visibility or invented alternatives.

Gallery examples: `time-input`, `calendar-swatch`, `busy-indicator`, `wheel-picker`,
and `mobile-sheet-parts` under `/app/component/ui`. Verify complete flows on signed-in
Calendar: desktop/phone, narrow/wide panes, themes, keyboard focus, reduced motion,
loading/errors, recurring edits, and save failures/retries.

## Related calendar behavior

Opening a calendar row in Home clears its loaded reminder dots immediately;
failed read writes restore them. Opening event details directly from the grid
or by a link to the event also marks the event's notifications read, a join
request's included: seen is not answered, so the row stays listed until the
request is settled. Verify these on desktop and mobile, including a delayed read
response and a failed write followed by another click.

Grid views mount seven stable slots. Slots leaving the three-page buffer
receive new dates during scrolling. Desktop keeps 2,001 stationary snap
targets. Touch uses 121 and recenters after ten pages at idle. Near either
edge, a released native snap must report `scrollend` at the exact target and
stay there for another frame to count as idle before the usual 350 ms of quiet.
Check rapid flings past 60 pages in both directions, rotate, jump to a
different year and return to Today in Day, 3-day, Week and Month.

On touch, opening the route shows the header and grid skeleton immediately.
The shell, visible page and time grid then build on successive frames.
The native mobile apps checkpoint this work and the first occurrence fetch.

When the calendar opens, and when its view changes, only the visible slot builds
its grid; the others follow one per idle moment while the pager is still,
nearest first, once the visible page has loaded (Safari and the iOS app, which
have no idle callback, wait 180 ms after a paint between builds). On the phone
apps, until the cache has served a week from its own records (a cache that is
starting, or answers but fills slowly, sends every week to the server too), only
the visible page's two neighbors build. A view change keeps the date shown and the hour scrolled to.
Switching between Agenda and a grid view swaps only the view area, keeping the
workspace and sidebar mounted (and preserving the date and scrolled hour).
Next, Previous and Today build their slot before it paints; a swipe builds a
slot on the first scroll sample that shows any of it. Every built slot renders
its real dated grid throughout gestures and loading. FullCalendar
instances survive recycled date assignments and are replaced only when the view type
changes. Phone Month uses MonthGrid without a hidden FullCalendar. Scroll position
stays shared. No projected page or separate shared live grid sits behind the real grid.
Ten exact data ranges stay warm once the visible page has loaded (on the phone
apps, once the cache has also served a week): the seven slots' periods and three ahead
of the pool, so opening the calendar reads one range first.
The pool already retains three periods behind the viewport for a reversal. Reversing direction swaps the lookahead; obsolete observers
release reads unless another consumer needs them. Pending
event reads leave the grid and its loading state navigable. On the iOS and Android
apps, the period holding today and the calendar list remain on the device for a
week; fresh reads replace those restored results. Other periods are not kept, so
a launch restores and rereads one range, not every range the pager had read.

Period headings follow the live viewport position. Each recycled slot updates
its real grid immediately, independently of occurrence readiness. Page
owners remain mounted and undimmed while occurrences load. An uncached range never shows events
from the previous range. The existing representative event skeletons appear immediately,
without synthetic FullCalendar events. Week/Day use sparse blocks with varied start times
and durations, plus separate all-day bars. Month mixes bars and subtle text lines without
placeholder dots or time chips. Phone Month places these skeletons on its visible card,
with no backing FullCalendar. Patterns stay stable for each date and clear date headers.
There is no minimum hold: incoming events replace the skeletons as soon as they are ready,
with the existing short fade. Changing period carries feedback into the new cells.
Check Day, Week and three-day views after a partial swipe and after settling:
all-day lanes, event columns, time labels and scroll position must not jump.
Dragging, range selection and event editing belong only to the settled active
grid. Long touch/trackpad sequences must keep adjacent real grids visible;
recycled inactive pages must not take keyboard focus.
Background refreshes retain current events without skeletons or a transient loading
pill. On a cold reload, the first event paint waits for calendar metadata so events
appear in their configured colors. A list read with no list on screen gives the
cache the read deadline, then takes whichever of the cache and REST answers
first, as week reads do; a failed REST read waits on a cache that has answered
before (`calendar.read_list` records the source and why). On the phone apps a
cache whose engine has not opened is not asked: the list comes from REST
(`not-ready`). A handoff between the cache and a read without it for the same user and
date range keeps the visible events and calendar list while the new reader loads;
changing the user or date range must not retain the old events. Verify both handoff
directions with delayed responses and delay calendar metadata past occurrences.
If metadata fails, events remain usable with the default calendar presentation.
Provider backfill shows a persistent `Syncing your calendar…` banner above the
grid, on desktop and phone: `Events are being imported. This may take a while.
You can keep using Macro as normal.` It names no provider and shows no
progress: the server reports one sync status across all of the viewer's
calendar accounts, with no per-account or per-calendar import state. An Outlook
import reads a window from a year back to two years ahead one event at a time,
so the current month can stay empty while events on other dates have already
arrived. The banner never suggests turning the calendar off, which deletes
Macro's copy and starts the import again.
The banner stays visible as partial results arrive and disappears when sync finishes.
A routine sync of an already imported account never shows it.
With the GraphQL calendar cache, months already in the cache fetch nothing, so
the client reads the status itself: when the cache starts, whenever it catches
up with the server (a Soup or gateway reconnect, coming online, becoming
visible after five minutes hidden),
and every minute while the server says syncing. That read asks for one
occurrence through the network-only client, so it writes nothing to the cache,
and neither it nor delta sync and backfill start before the cache engine has
finished starting (backfill also waits one chunk delay before its first month). Verify a reload during an
import: load the calendar while the server reports syncing, let the background
backfill settle, reload the same tab, and confirm the banner is back.
Errors retain the separate retry state. Verify delayed occurrence
responses: switch Month/Week/Day rapidly and navigate without blanking the grid.
Confirm mixed event shapes, stable positions, clean handoff, and an uncovered Retry.
Reduced-motion mode disables pulses and transitions. The page stays busy until the
handoff starts. Hidden pages do not animate. Resize to confirm skeleton alignment.

Imported Google all-day events whose start and end dates match display as one day.
This also applies to recurring instances and moved exceptions. Sync keeps the
original provider dates without editing the Google event; reversed dates remain
invalid. Verify that a calendar containing both such an all-day event and an
ordinary timed event completes sync and shows both.
The [calendar component fixture](media/calendar-import/one-day.png) shows a
normalized one-day occurrence beside a timed event on the same date.

Imported timed events with identical start and end are points: they show a compact
chip with one time and `No duration` in details, and do not block availability.
Future points also appear in the app rail's Upcoming events, without becoming ongoing meetings.
Grid dragging and resizing are disabled for points. An owned point's metadata,
RSVP, and deletion still work; metadata saves preserve its exact provider time.
Creating an event or changing its time requires positive duration. Shared points
remain read-only and appear only when their details are shared.
An existing Macro call can keep its schedule during point metadata edits; adding
a new Macro call requires giving the event a duration first.

Calendar reads come from the local GraphQL cache when `enable-graphql-calendar`
is on (PostHog in deployed builds; locally, turn it off in the stack's flagPig
dashboard to test reads without the cache). A viewport read without the cache (the flag off, no cache host,
an older native engine, or a direct read past the deadline) asks the server's
GraphQL `CalendarOccurrences` through the fetch-only client, which writes nothing
to the cache (`fetchUncached` in `calendar/graphql/network.ts`). The web app
no longer reads the REST occurrences route (`GET /calendar-events`): the first-sync
check asks the same GraphQL query for one occurrence. The server route stays for
clients that still call it. A range the cache has covered renders with no occurrence request, and a far
jump fetches only the uncovered weeks. Cached records survive deploys, so an
occurrence cached by an older build can lack a field the current one selects;
a covered range with such occurrences refetches once instead of rendering
without them (span `calendar.refetch_unreadable_occurrences`). A
`refresh_calendar` poke, reconnecting, coming online, or returning to the tab
runs one `CalendarChanges` delta that
applies edits made elsewhere. While a view reads occurrences in a visible tab
(a calendar view, an invitation's day, or the rail's next-meeting badge, so
nearly every desktop tab), a delta also runs 30–35 s after the last one in any
tab of the browser, whatever started that one, so an edit whose poke was lost
shows within that. Tabs share the cache, so each announces a pass that read
the server (`graphql-calendar-delta-pass` on the cross-tab bus) and the others
put their fallback off, unless one holds a direct answer or notice of its own
that no pass of its own covered, or its last pass failed: one fallback pass per
browser, from whichever visible tab's randomly offset timer fires first. The delta tracks the user's own inboxes and the
ones delegated to them, not teammates' shared calendars. When an inbox becomes
visible after weeks were cached, the cache drops what it holds and refetches
the visible weeks: it never adopts the new inbox from a page, so the delta
leaves it out and the server resets. That includes the first inbox of a user
whose weeks were cached with none; with no inbox the delta asks for the
server's watermark only. Span `calendar.delta_sync` records
`calendar.delta.trigger` (what started the pass: `notice` for a poke or a
write settling, `fallback`, `read`, `retry`, or a scheduled reason such as
`start` or `reconnect`), `calendar.delta.reset` (`first_link`, `new_link`,
`retention`), `calendar.delta.pages`, and `calendar.delta.unchanged` (the pass
found nothing new while the cache was caught up, so it committed nothing and no
view read again). RSVPs, edits, deletions, and creates show at once
through the durable mutation queue: a rejected write rolls back with the usual
error, and a write made offline stays visible and replays on reconnect. Native
apps whose engine lacks the calendar cache commands read without the cache. On
the phone apps, a viewport read while the engine has not opened (`isReady()` false
or `disabled`) reads the server at once (`not-ready`) instead of queueing a cache
read behind its startup; if the server read fails, it reads its range once the
engine opens (`whenReady()`). Desktop and the Mac app still queue that read. Until an open
cache answers its first calendar read, concurrent viewports share a single startup
read, bounded by the one-second read deadline (visible time). Each then reads its own range
from the ready cache; after that shared read expires, unanswered viewports read the server
immediately (fallback `not-ready`), and one whose server read fails still takes its own
range from the cache if the cache answers within the ten seconds below. A first read the cache refuses fails every
viewport waiting on it with its error (`cache-error`), and an engine without
calendar ranges answers all of them `unsupported`. Writes use REST, so a
cache that is slow to start or fails ("Local cache unavailable") never leaves the
calendar on skeletons. Writes in
that window behave as without the cache: offline, they roll back with an error
instead of replaying. After the cache has answered, a viewport follows the read
policy every cache read follows (`queries/cache-read-policy.ts`): a refused or
timed-out cache request (another tab handing over the database) reads the
server at once, and a cache path still running after one second of visible time (a read,
coverage commit or write acknowledgement waiting on an owner change) starts a
direct read beside it. Whichever answers first decides, and a cache answer
cancels the direct read. The cache path keeps running, so the week is cached
once it finishes; on the phone apps, where every page crosses the native bridge
twice, a server answer ends the cache path's page fetches and commits instead; every viewport gets the same second, however many others are
overdue. A direct read that has not answered after 30 seconds of visible time
fails (`cache_read.direct.timed-out`), and so does one while calendars do not read
the cache (flag off, no host). If the direct read fails, the viewport
waits up to ten more seconds of visible time for the cache path (the host bounds
each cache request at ten seconds, but not a coverage commit or a write
acknowledgement) and then errors. A query cancelled before its read starts
reads nothing. A viewport whose query is cancelled (it closed, or the account
changed) stops waiting at once, even on the shared startup read, and records no
outcome; the cache path follows that cancellation until the viewport read
returns, also through a starting host's late answer, and the read leaves no
listener on the query after it returns; once either wait ends, the cache path,
whether the host was ready or still starting, starts no delta, no fetch of an
uncovered week, no refetch of unreadable occurrences and no further read of the
week from the cache, whichever step it has reached (a page already answered
still commits its coverage). When another cache host replaces the one a
viewport reads, a read still out on the old host, or a retry waiting for the
network, reads again on the replacement. The viewport's own read already
running there stays, such as one a refresh started while the old read was
cancelled; another query client reading the same week there does not count. When a
viewport's transport changes (a host arrives, returns or leaves, also while the
viewport is closed), its key takes the other transport's events and reads once
if it holds nothing or an answer fetched before the other key's, at once when
a viewport already shows that key; a key holding the newer answer keeps it and
reads nothing. Only a fetch counts as an answer: a copy counts as the answer it
copied, an optimistic patch changes nothing, and a failed write's rollback puts
each viewport's answer back with when that answer was fetched. It restores
only a query still in the cache as it was when the write went out: one removed
while the write was out (its viewport closed and the query was collected)
stays removed, and one created again under the same key keeps what it
fetched, since neither held the write. Two failed
writes whose times overlap restore in the order they fail, so the second can
put back the first one's patch until the settle refresh reads again (a known
limit). Retry takes the same path. Span `calendar.occurrences.read` (always kept
in the native apps until the cache has opened and answered, perf-sampled
otherwise) records whether the host had opened and answered
(`calendar.cache.host_ready`, `calendar.cache.answered`), which path answered
(`calendar.read.source`), the outcome (`calendar.read.outcome`: `cache`,
`older_cache`, `direct`, `cancelled`, `failed`) and why it fell back
(`calendar.read.fallback_reason`, `calendar.read.cache_error`), with the shared
`cache_read.*` attributes (`cache_read.waited_ms` also when it fails or is
cancelled) and `cache_read.direct.*` events; server reads run inside it. A failed read sets
`error.type` (a refusal code, `http-<status>`, `graphql`, `network`,
`timed-out` or the cache failure kind), never the error message. Every outcome counts
in the tab's `graphql_cache.read.summary` under surface `calendar`, including
reads with no cache (an answer as `no_cache`, a failure as `direct.failed` or
`direct.timed_out`), which have no span. Deadline and cache-error fallbacks also log
`calendar.occurrences.cache_fallback`. A failed GraphQL fetch of an uncovered
week also reads the server directly, as `fetch-error`, without that log.
A week the cache covered is only as current as its last delta, while a direct
answer shows the server as it is, and a change notice (a `refresh_calendar`
poke, a write settling) says the server holds something the cache may not. So
once the server has answered a viewport directly, or a notice has arrived, the cache answers
only after a delta that read the server since, also when that happens while a
read waits for its range, on a ready host or a starting one: the read waits
for one (`calendar.read.catch_up` `held`, or `retried` when it retries a failed
one whose backoff has passed; `waiting` when the direct read answered at the deadline
first). A failed delta also retries on its own, after 2, 4 and 8 seconds, then
waits for the next pass, a poke's or the 30 s fallback's; one can fail while another tab hands over the
database. Until a failed delta's backoff ends (doubling up to 30 s; coming
online or a successful pass ends it), a pass that a scheduled signal asks for
(start, a reconnect, a cache restart, becoming visible, a poll) waits for it; a
`refresh_calendar` poke or a write settling still runs one at once. A cache that cannot be brought forward (`behind`) reads the server
(fallback `behind`, also logged) without fetching the week's gaps, and answers
from its older copy of a covered week only if the server read fails too
(`calendar.read.older_cache`); a viewport that stops waiting selects no
further page of that copy. A read asks the sync controller mounted for the
host it reads, when it needs one: a returning host's first read can start
before that controller is installed, or while the retiring host's still is,
and still waits for its own host's delta. With no controller for its host, a
cache counts as `behind` once the server has answered a viewport directly on
this page. A change in the cache rereads a week the server answered directly
only once the cache holds what that answer showed: the last complete delta, or
the one running, read the server after it. Until then a reread would run a
delta first, and that delta's commit would be the next change; such a week
therefore misses another tab's pending write to it until a delta that read the
server since commits. A week the cache answered rereads on every change, and
when it cannot catch up reads the server. A failed write's rollback puts back
which path answered each viewport with its answer. A reread a change in the
cache starts waits for the cache, for up to ten seconds of visible time,
instead of racing the server after one second
(`calendar.read.waits_for_cache`): the change is in the cache, and a direct
answer would leave the cache behind the week again, so a cache range slower
than the deadline would otherwise read the server, catch up and commit on every
change it was told of. The query's retry of such a read waits too. One the
cache gives no answer in that time, or fails, reads the server alone and ends
the cache read.
A cache that neither a direct read nor a notice has overtaken reads nothing
directly and runs no extra delta, even after a failed one.
Without this, an event a direct read had shown, such as one just created, would drop
off the grid until a later delta. A notice refetches the viewports once its
delta finishes, or after one second of visible time while it is still running
(so in a hidden tab a write's awaited refresh settles once the tab is visible
again), and those
reads wait for it or read the server; viewports not on screen refetch when they
mount. Without this, an event deleted elsewhere (a booking its guest
cancelled) stayed in the grid and in Upcoming events, which reads the same
occurrence viewports, until a reload whenever the poke's delta failed or was
held behind another tab's database handoff. A notice that arrives while a
viewport's read is out joins that read, which may predate the change, so the
viewport refreshes once more after it settles, as refreshes are spaced: once
for every change during that read, and only once the tab is visible. A
viewport nothing shows (its query disabled) has no read to join, so the
refresh waits for that read to end instead; its next refresh finds it idle and
marks it stale, and it reads again when shown, as a first read on the
one-second race. While the
cache is behind,
a week a pending write shaped (an edit, RSVP or create still in flight or
queued) answers from the cache without catching up
(`calendar.read.pending_write`), since the server cannot show the write; the
write's settle refreshes it. It first reads the week a second time, because
the cache can move on while the first read is out (a failed write rolls back,
another viewport fetches more of the week). A second read that fails answers
with the first (`calendar.read.pending_write_reread` `failed`); one the write
no longer shapes, because it settled or rolled back, catches up as any other
read does (`settled`). Span `calendar.occurrences_refresh`
records how the refresh's delta went (`calendar.delta.outcome`: `synced`,
`failed`, `deadline`, `cache_starting`).


During a quick or scheduled call, signed-in participants can open **Call chat**
with **Open chat** at the bottom-right. On desktop, **Copy Meeting Url** sits at
the bottom-left and becomes icon-only in narrow panes. Active phone calls fill
the viewport, with persistent Back and Copy Meeting Url header islands. Media/chat
controls sit below the video, hide after four idle seconds, and return on tap;
chat and settings keep them visible. Back returns to the app without hanging up.
Tap or click a participant to focus them; tap again to restore the grid.
Talking participants have an accent-colored border.
Desktop chat fills the call content height; phones use a bottom sheet. Messages
persist with that call session and are visible in its recording page after it ends.
Guests can open the same call discussion and read and send text while connected;
their messages show their name with **(Guest)**. The signed-in composer’s `@` menu includes Macro and available agents;
mentioning one invokes it in the call thread. Reply on any live message, including
your own, quotes it in the bottom composer. Verify the reply preserves a draft,
an agent reply appears, and messages remain in the saved history; starting a
new session from the same meeting link must start a separate chat thread.


Phone event creation and editing use the single grouped sheet described above.
Recurring scope opens from Save in the fixed footer, and dismissal preserves dirty-draft confirmation.
An event created from Home's **+ New** → Event opens the calendar on it once it saves, with its
details showing; events created inside the calendar stay where they were made.

On phones, event details use inset round action buttons and a transparent RSVP
footer pinned above the bottom safe area while long details scroll behind it
(events without RSVP keep the full scrolling body). Answering a recurring
invitation opens a rounded glass sheet: choose `This event` or `All events`,
then `Save response`. Cancel or Close returns to the event details without
sending a response.

While an event response saves, a small spinner appears beside `Going?` within
the RSVP footer on desktop and mobile; the row and buttons stay in place.
Failures appear below the buttons inside the padded footer and allow retrying.

Calendar connections live in **Settings → Calendar** (`/app/settings/calendar`).
Connected calendars offers Connect account (pick Gmail or Outlook / Microsoft 365,
then consent; Outlook is offered only to accounts with the `enable-outlook` flag,
and without it Connect account goes straight to Google), Connect calendar for accounts missing calendar permission (consent
again for that account at its own provider with its address preselected, as
Settings → Email's Enable calendar does), and Disconnect with confirmation. When
the only linked account lacks calendar permission, the Calendar accounts row
shows just a filled Connect button for it, with no account list or
visibility note. Disconnect removes calendar access/data, not the Gmail connection.
Settings → Calendar lists only the viewer's own inboxes. The **Enable calendar**
toast
follows the same rule: it asks once per own inbox missing calendar permission,
never for an inbox another Macro user delegated to the viewer (a **Shared** row
in Settings → Email, whose per-inbox Enable calendar button stays available).
The calendar view counts a working delegated calendar as a connection, so it does
not ask its viewer to connect again. A newly connected account hides the generic
invitation immediately, without waiting for occurrence loading. Repair actions still
apply only to the viewer's own inboxes: Calendar is off, Enable calendar, and Reconnect
retain their provider-specific consent. Setup always sits above the grid rather than
covering an empty calendar. Phone setup cards use the calendar's rounded card edge
and put the text above the action.
An own inbox whose calendar used to sync but lost calendar access without the
user turning it off (a Google grant from before Macro narrowed its calendar
scopes, which the server turns off and clears hourly) shows **Calendar for
<address> stopped syncing** with **Reconnect** even while another inbox works;
Reconnect asks for calendar access alone, and the re-grant re-imports its events.
For the same inbox the app-wide toast reads **Calendar stopped syncing** with
**Reconnect** (shown again even if an earlier Enable calendar was dismissed), the
sidebar card reads **Calendar stopped syncing** with **Reconnect calendar** (also
past an earlier dismissal of the card), and the calendar settings menu says
**Reconnect**. A calendar that was never connected keeps Enable calendar, Grant
access and Turn on calendar, unless its mailbox needs a full reconnect: then the
calendar view, the card and the menu all offer Reconnect, asking for the mailbox
and calendar together. The signal is the inbox's calendar data
(`has_calendar_data`) beside missing calendar permission: Macro creates the
calendar account only from a grant with the capability and keeps it when the
capability goes.
Account checkboxes show/hide all child calendars; partial selection is shown as
mixed. Individual calendars can also be shown/hidden. The account color is the
default for its calendars; a child color overrides it. Click a color dot to open
the theme-matched picker: drag the color field and hue slider, choose a named
swatch, or enter a three- or six-digit hex value. Arrow keys adjust the focused
color field (Shift makes larger steps). A drag or key press saves once, on
release. **Reset to default** clears the override. Events fill with a color
the person picked (the calendar's own or the account default) exactly, with
white text where it contrasts more than dark; a provider's color is evened out to a bounded
lightness and stronger chroma under dark text. A calendar's own color is
saved for the person's account (`calendar_color_preferences`, `PUT
/calendar/calendars/{id}/color`, GraphQL `setCalendarColor`), so it follows them
to every device, and each viewer of a delegated inbox picks their own; the calendar
list returns it as `customColor` beside the provider's `color`, which sync keeps
updating underneath. Colors this browser saved before are uploaded once and
dropped locally only after the server confirms them. The account default color
and visibility stay in the calendar's browser-local preferences. None of it
changes the Google or Outlook calendar or booking conflict checks.

Each calendar row also has a **Busy** switch (`<name> counts as busy`), right of
its color dot: the saved, per-user `calendar_availability_preferences` choice
(`GET`/`PUT /calendar/availability-calendars`). It is a switch, not a checkbox,
and its visible `Busy` label sets it apart from the visibility checkbox on the
same row; hiding a calendar never changes it. Every calendar counts until the
user turns Busy off, and one choice governs every reader of busy time: booking
slots, reschedule slots and the agent's booking tools (`MacroCalendars::busy`),
team availability, and the agent and SDK `contributesToAvailability` labels.
An event still blocks time when another copy sits on a Busy calendar, when its
calendar is unknown, or when the user is in the meeting and has not declined it
(`labels::attends_meeting`): invited as a guest, or organizing it with other
guests on a copy they can change. The user's rows are the addresses of inboxes
they connected themselves (`own_organizers`), never `is_self`, which marks the
row of whichever inbox synced the copy, a delegated inbox's owner included; so
a delegator's meetings and declines never decide the delegate's time. A solo entry listing the user's inbox as its
organizer, as Macro writes on a primary calendar, and the mailbox organizer row
Outlook puts on every event of a read-only calendar are not meetings. The switch shows once the setting loads,
saves at once and restores itself with a toast when the save fails. Phones reach
the same rows from the global mobile Settings sheet's **Calendar** page or from
Calendar's drawer → **Settings** → **Availability** → **Busy calendars**. The latter
is a full-page drill-in, not another drawer, that lists each account's calendars
under its address, as the drawer does. Visibility and colors remain separate
controls in Calendar's navigation drawer.

The **Sidebar** section's **Next meeting countdown** switch (on by default, saved in
the same browser-local preferences) controls the app rail's Calendar badge:
`Now` during a meeting, or minutes until one under an hour away. Turning it off
hides the badge and stops its upcoming-events fetch. The row previews the
Calendar button beside the switch, with a sample `23m` pill only while it is on.

With `enable-calendar-tasks` (read with `enable-task-start-date` by
`useCalendarTasksFlag`), a persisted collapsible `Tasks` section sits directly below
the mini calendar, above Booking links: the viewer's open tasks (the Tasks view's
My tasks, default statuses) with a due date or planned time, plus tasks explicitly
added to this list. Explicit additions come first, newest first, then automatic
dated tasks soonest due first and planned-only tasks. Stable ID ties keep equal
dates in the same order after refetch. Five rows show initially; Show more reveals
and pages through the rest, and Show less folds it back.
The header's `Assigned to me` is a fixed label. Its **+** opens **Search tasks**:
it offers up to eight recent tasks in the existing Quick Access ranking, excluding
listed tasks and tasks known to be completed or canceled. It reads the existing
cache window without additional hydration or a new backend query; fewer or no suggestions
are valid. Typing filters that list at once (`matchesTokenSubsequences`, as the
composer's Task tab does) and keeps it in its order, then appends, once each,
the open tasks (Backlog through In review) the viewer can see that the indexed
name search finds (`sidebarTaskSearchRequest`: any assignee, dated or not, 20 a
page), whose answer never moves the rows above it; rows kept from an earlier
query stay only while they match. The skeleton shows only while nothing matches
yet. Picking one adds it at the top without setting a due date or planning time.
The existing Show more/Show less choice stays unchanged, and additions retain
their saved order after reload or background refetch. Arrow keys move through results, Enter adds, and
Escape closes and returns focus to the opener. With no matches the picker says
**No tasks match**.
An empty sidebar says **No tasks in this list**. An added row exposes Remove when
removing it takes the task off the list (`calendarTaskRemovable`): no planned time,
and undated or not assigned to the viewer; the viewer's own dated task stays listed
through its date anyway. Remove shows on hover or keyboard focus (always on touch);
this changes only list membership.
The IDs persist per user in browser storage (`calendar-added-tasks:v1`), following
the collapsed-section preference. They survive reloads on this browser. A saved
task that gains a due date or planned time appears once in its saved position.
Completed, canceled and inaccessible tasks stay out; reopening an added task brings
it back. An explicitly chosen task stays even if not assigned to the viewer; the
automatic dated list remains assigned-to-me.
Planned membership follows the existing next-28-days planned marker window.
On a phone, the menu's Tasks header opens the same picker in a sheet. A row's circle completes the task (as the Tasks list does): it
ticks at once and the row stays until the list drops it (about a second), or
unticks if the save is refused. When a row that holds keyboard focus leaves,
focus moves to the next row's circle, else the previous row's, else the section
header (the phone drawer's `Tasks` heading); focus a mouse press left there is not
moved. The row opens the task in a new split beside
the calendar, or focuses the split already showing it; on touch it opens in place. Every task in the calendar's Tasks list (assigned to the viewer, explicitly added in `calendar-added-tasks:v1`, or with a planned block in the next-28-days window) with a due date, completed ones
included and canceled ones not, also shows on its local due day with a flag
(red once overdue) without duplicates; tasks assigned to others that are not in
the list stay off the grid. Whole-day due dates render as rounded chips in Day, 3-day
and Week's all-day row, while timed due dates pin to their hour on the time grid
(`TaskDueTimedMarker`, `calendar-task-due-timed`); non-touch views keep the inline checkbox while touch drops it (`showTimedDueCheck: !isTouchDevice()`) so tapping a timed due pin always opens its Due date card (completed pins swap the flag for a decorative check on touch), and container queries hide the pin's time below `5rem` so narrow phone Week columns don't overflow. Month, phone Month's day
sheet and Agenda show them as well (Agenda prints the due time when timed).
Clicking a due flag, or pressing Enter/Space on its focused chip, opens **Due date**
in the same card family as planned time (a bottom sheet on touch). The task title
opens the task; the card shows Due, Project and Assignee when set. Tasks assigned
to the viewer with edit access offer completion, the existing Start/Due picker,
and **Plan time** when calendar sessions are enabled. Completed tasks keep their
deadline read-only; tasks assigned only to someone else are view-only. A card
whose task is listed only because it was added (the same rule) offers **Remove from
calendar**: it drops the ID from `CalendarTaskMembershipProvider`'s preferences
(`calendar.tasks.remove`, with `calendar.tasks.surface`), closes the card and returns
focus to the task's day (the grid's day cell, or the Agenda day section the row
sat in), and the flag and list row leave at once. All-day
chips, like timed pins, omit the inline checkbox on touch so its expanded hit
target cannot swallow a tap intended for the card. Escape closes the active
picker before the card and returns focus to the due chip. Opening details traces
as `calendar.task.details`; access is resolved only for the one open card.
 Chips sort after a day's events, so they are the first to fold
into the all-day row's `+N more`; while that link hides one it carries the flag
(`Includes tasks due`, or a red `Includes overdue tasks` if a hidden task is
overdue), and in a day too narrow for both (phone Week, a narrow Month) it reads
`+N` beside the flag. Phone Month's own `+N` carries no flag. Due days are read
through `startDueOf`, as the task's pill reads them. Pages read fixed 91-day
windows of due dates (`taskDueWindows`), so adjacent pages share a read; a page
shows no flags until every primary window covering it answers, while chunked
by-id reads for hand-added and planned tasks (shared with the sidebar through
one workspace-level `CalendarTaskMembershipProvider`, so the grid still gets
them when the desktop sidebar or phone menu is closed) merge in without delaying
or blanking the viewer's own flags while loading or on failure.
With the flag off nothing mounts and no task query runs.

With `enable-time-tracking` too (`useCalendarSessionsFlag`, which also gates B on a
Tasks row and the planned-time blocks below), the desktop slot popover for a new timed event offers a
**Task** choice beside Event and Out of office (`ComposerKind`, through
`ComposerTaskTabContext` from `CalendarDesktopPlacement`; phone and agent
composers have none, and an all-day draft or an edit hides it). It keeps the
popover and its size: the title becomes a task search (the typed title seeds
it and comes back from it, and stays in the draft meanwhile, so closing asks
before discarding it), my open tasks list first, soonest due, then the other open
tasks the app's task search finds (`useComposerTaskSearch`; a read that fails
with nothing listed offers the sidebar's retry), above the slot's time and
Cancel / **Plan**. Arrow keys move through the tasks from the search,
Enter or Plan plans the selected one on the slot (`usePlanSpan('calendar.popover')`)
and closes the popover, Escape closes it as before, a slot that can't be planned
(ended, over 24 hours, more than a year ahead) says why with Plan off, and a
refused plan shows its reason in the popover. A click on the Task choice moves
focus to the search, and one on Event back to the title; arrow keys keep it on
the choices. B on a focused row of the Tasks section plans time on that
task (see Planned time in the tasks walkthrough).

With `enable-time-tracking` too (`useCalendarSessionsFlag`), every grid page
(not phone Month) and Agenda window mounts `CalendarSessions`
(`calendar-view/views/calendar-sessions.tsx`) inside a `TimeTrackingProvider`. It
reads the viewer's planned sessions and logged time on tasks through time
tracking's shared windows (`createPlannedSessionsInRange`) and draws them as timed
blocks (`calendar/core/calendar-session.ts`, ids `task-session:<id>` and
`task-logged:<id>`): planned cards with an opaque filled surface (`color-mix(in srgb, var(--color-accent) 12%, var(--color-surface-2))` in both light and dark themes), left status rail, and
time text (`shouldShowSessionTime`: two lines with a range at 30m+, one line with the start time at 15m and Month; narrow Day and 3-day views keep time while narrow Week hides time unless dragging or resizing, and blocks narrower than `4.5rem` hide the checkbox and non-drag time via container queries), logged tinted, and a planned
block that ended unlogged on a dimmer fill with a dashed border (missed). Selected planned blocks highlight on
the grid and show resize handles; moving or resizing displays the live time
range and duration on the mirror while ghosting the original slot. Dragging a desktop Tasks row (a FullCalendar
`Draggable` over `data-calendar-task`) onto a timed slot opens the slot popover
beside it (`CalendarTaskDrops` / `TaskDropQuestion`). **Plan time** is selected
on every drop: Enter or **Plan** adds an hour there, snapped to 30 minutes,
including another session on an already planned task. Left/right arrows switch
between **Plan time** and **Due date** and keep focus on the choices. Due date
previews the due pin at the dropped time on the grid and strikes through any previous
due date in the popover; Enter or **Set due date** saves the dropped date and time.
Escape, Cancel, Close or a press outside before saving discards the preview and
changes nothing; an outside press on the grid does not also create an event.
A span the planning flow refuses (including one that has ended) opens on Due
date, with Plan time disabled and the refusal shown. A failed plan stays open
with its reason. Dropping on the all-day row or a day in Month sets a whole-day
due date immediately, without asking. Due-date writes reuse the task date
picker's start/due adjustment and property mutation, including optimistic updates,
rollback and failure toast; neither that picker nor this drop adds an Undo toast.
The handler reads the dropped task by id, so rows loaded beyond the sidebar's
first page work too; Escape or another drop cancels a pending read. Task reads
and date saves share a per-viewer/task queue across calendar mounts, and each
due confirmation rereads the settled task before calculating its changes. When
both dates move, each save waits for the preceding one and a failure or account
change stops the rest.
Planning keeps `time.session.plan` with `time.surface=calendar.drag`; due-date
drops trace as `calendar.task.drop_due` with the task id and day/time target.
All of this is desktop-only and under `useCalendarSessionsFlag`; due-date drops
remain available when the page's planned-session reads fail.
A planned or missed block of
an open task moves by drag (long press on touch), resizes by its edges, and
Option-drag plans a copy; logged blocks and a closed task's blocks don't move. A
block's circle completes its task, and a closed task's sessions that have not
started are hidden (`blockDropsOnTaskClose`); completing a future block from its editor closes the overlay first, and non-keyed `<Show>`/`<Match>` retainers in `CalendarSessions`, `PlannedTasks`, and `CalendarChipContent` prevent stale reads during reactive teardown. Clicking a block — or clicking a Tasks sidebar row's separate planned-time mark
(or pressing `B` on a planned row) — opens a popover (a bottom sheet on touch)
headed **Planned time**, with the task title (opens the task), labeled Day
(`WhenMonth`), Start and End (`DesktopCalendarTime` on desktop, `PhoneClockPill` +
`PhoneClockWheels` on touch), and a Duration preset menu (`15m–2h`) that save immediately via `writes.move` (`time.session.move` trace with `calendar.session.edit.field`)
with optimistic updates and rollback on failure. Start/Stop timer is the primary
action, `Log <length>` is secondary on an eligible block, and the trash button
**Remove planned session** sits at the far edge of the footer. Overnight spans
show the end day; running and completed states are named in the heading. Escape closes nested pickers first,
then closes the popover and restores focus to the block or sidebar mark. A Tasks
row shows its planned time mark (`[calendar-check] 12pm`/`Thu`) separately from
its flagged due date (`[flag] Thu`/`Wed 4pm`) while one of its sessions in the
next 28 days has not ended. Start timer on a
planned or missed block starts the task's timer from that session
(`plannedSessionId`): `runningTimer.plannedSessionId` matches the live count to that block (`blockShowsRunningTimer`) even when it does not span now (timers started without a session still match whichever block spans now), the entry Stop saves replaces it, and Stop's reply
(`replacedSessionId`, or `stoppedReplacedSession` when a start on another
task stops it) turns the block logged at once, by editing the cached planned
and logged windows (`cacheStoppedTimer`); the `plannedSessions` push still
reads them again. Undo on that switch plans the block again
(`restoreSession`), and the restart's reply puts it back on the cached planned
windows and its task's list the same way. A server older than that field
refuses it, and so does the server for a session gone since the page read it;
the start then goes again without it (`running-timer.ts`). A server from
before the replaced session was in replies refuses a document selecting it,
and the write goes again without it (`StopTimerWithoutSession`,
`StartTimerWithoutSession`).
A server without the planned-session fields fails the reads: no blocks, and rows
don't drag.

Desktop `Booking links` is a persisted collapsible section below the Tasks section,
or the mini calendar without it.
Up to five active links appear with leading link icons and separate hover copy/edit
actions. `+n more` shows all active links, with search above ten or while a filter is
active. An open overflow stays available when refreshed links fit in the sidebar.
Rows open the existing booking details dialog; edit and Create open the existing
editor over Calendar, without changing its date, view, or overflow popover. Empty
sections show one compact `No booking links` row with Create. Manage all opens
Scheduling from the overflow footer, or from
the section when there is no overflow. Phone booking links stay in the navigation drawer.
The first sidebar, drawer, or Scheduling mount after a
primary writable calendar connects sets up the default personal booking link
(`usePersonalBookingProfile`). Until then the sidebar section and drawer offer
`Connect calendar` instead of links, the workspace's personal Booking links,
Availability and Booking page tabs show `Connect your calendar`
(`ConnectCalendarPrompt`) with no New, Create with agent, or search (nor its
hotkey), and the scheduling service refuses to save a first personal profile. A
profile saved earlier keeps its links and keeps saving. Each of those `Connect calendar` actions
(`useConnectCalendar`) first asks the viewer's own inbox that lacks working
calendar access for it, primary first, at its provider with its address
preselected, as the Enable calendar prompt's Grant access (or Reconnect) does;
a calendar the viewer turned off comes last, and only with no such inbox does
it connect a new account. It waits for the inbox list when it hasn't loaded,
and connects a new account if the list can't be read. Public
`/app/book/:profile/:slug?` pages accept bookings without Macro sign-in. Guests
choose an event on the profile landing page, then choose their timezone, date,
and time before entering attendee details. Date & time and Your details steps
show progress; the event summary and selected time stay visible. Choose another
time preserves attendee input. Event booking pages do not show an All meetings
link back to the profile chooser. Each shown month reads which of its days have
a start time (`GET /scheduling/public/{profile}/{event}/days`, one public
budget unit, in the visitor's zone); every other day of that month is disabled
(`aria-disabled`), and all of them while the month loads (`aria-busy` grid,
`Checking calendars…`). The page opens on the first day with times, in a later
month when the current one has none, and selects it; a month with none says
`No times in <month>.` with **Go to <month>** for the next month that has
times (looked for up to the link's horizon), and hides the times column. The month is one Tab stop
(`@corvu/calendar`, as the app's date pickers): arrows move a day or a week,
skipping days without times, Home and End to the week's ends, Page Up/Down a
month (Shift for a year), never before today. The Tab stop is the last day
clicked or moved to that has times, else the month's first day with times
(after a time zone change the page opens again in that zone); a new month keeps
its date, or its last day (Feb 28 after Jan 31), until its days arrive.
Choosing a time
moves the keyboard to the `Your details` heading, and Choose another time
returns it to that time.
A booking page whose profile read fails on the network or with a 5xx reads it
again up to three times (after 1, 2 and 4 seconds) while showing `Loading booking
page…`, then says `We could not load this booking page.` with **Try again**. A link
the server refuses (no such page, or not an id) says `This booking page is
unavailable.` at once, without Try again; a rate limit offers Try again without
retrying by itself. The private receipt reads the same way. A day's times read
the same way while showing `Checking calendars…`, except a 503 (a host's
calendar needs reconnecting or is behind on sync), then say `Availability could
not be loaded. Please retry or contact the host.` with **Try again** where the
times go. Try again reads that day again and leaves the keyboard on Refresh; a
503 or a refused read says so at once. A month whose days can't be read (any
error, a 404 from a server without the route or a 503 included) is read once,
without retrying, and then offers every day from today as before days were
read, each reading its own times as above; the next month shown asks again.
The private confirmation shows the meeting, date, timezone, location, and guest.
A booking page shown in a language other than English has a **Language** switch
(a radiogroup) at the end of the Macro brand's row: the visitor's language, named
in itself as Settings names it (`Deutsch`, `简体中文`), and `English`. The choice
is kept in the browser (`booking-page-language-v1`) for every booking page, the
receipt, rescheduling and cancelling included; the owner's page name, description
and meeting names stay as written. Embedded booking dialogs have no switch and
stay in the visitor's language.
In the native desktop, iOS and Android apps, standalone booking and receipt pages keep a
sticky **Back to Macro** button below the device's top safe-area inset. It returns to
the app through the router without reloading, including while the page is loading
or unavailable. Browser pages and embedded booking dialogs omit this button.

The website can frame the booking page and receipt without duplicate Macro
branding. A completed booking notifies the same-origin parent page; other sites
cannot frame these routes.
Uncertain calendar writes retain the booking and show its private receipt while automatic recovery runs.
When a booking gets no answer (the connection dropped, or the server failed), the details step
shows `Finishing your booking` and resends the original request by itself (after 1, 2, 4, 8, 15
and 15 seconds); after four unanswered resends it says `Still finishing your booking`, and after
six it stops and offers `Try again`, which resends the same request. Each resend that reaches the
server before a booking exists spends the link's public booking budget, hence the cap. A refusal
of an automatic resend also stops there with the request held, since the first send may still be
reserving; only the visitor's `Try again` settles a refusal. A refusal because the time is no
longer free (a 409: someone else took it, or its day filled) says `That time is no longer
available. Choose another time.`, reads the day's times again and returns the guest to them with
their details kept; rescheduling to such a time does the same with the new times, choosing none.
Other refusals keep their messages. Never create a replacement booking. Receipt pages poll while the calendar update is
pending: every 2 seconds while `processing`, every 5 while a failed write is being retried. A receipt
read that fails on a dropped connection or a server fault (not a 404 or 403) is retried three times,
and a receipt that still can't be read offers `Try again`. A link the server refuses outright (404,
403, 401, 410, or 400 for an id that is not one) says the booking link isn't valid, without
`Try again`. A cancel or reschedule from the receipt
that gets no answer is not a refusal: the server finishes it anyway, so the receipt reads the booking
back and shows `Cancelling your booking` or `Moving your booking`, reading every 2 seconds until the
booking shows the change made, and says the change failed only when a read at least 10 seconds after
the lost answer still shows the booking unchanged (the server checks the booking, and for a move the
new time, before it writes anything). The `scheduling.receipt.unanswered_change` span covers that
wait, with `scheduling.change.kind` and `scheduling.change.outcome` (`applied`, `not-applied`,
`superseded` or `left`). Any other `processing` booking reads `Updating your booking`: a
booking is `processing` while it is made, moved or cancelled. A cancelled receipt drops the line
about keeping the private link. The private
`/app/booking/:id#token` receipt supports cancellation and rescheduling; preserve
that private link. Rescheduling defaults to the browser's time zone; `Your time
zone` controls both the selected calendar date and the displayed times. Changing
the zone clears the date and times and discards outstanding availability results.
Calendar provider failures show an error; they never report a
confirmed booking. Current integrations check hosts' connected calendars that
count as Busy in Settings → Calendar (every calendar unless turned off) and
write invitations/Google Meet through the existing calendar service. A calendar
whose sync is failing blocks booking only while it counts as Busy: a transient
failure still offers slots around its stored events for 45 minutes after its last
successful sync (a day later for a Google holidays or birthdays calendar, which syncs
daily), and past that, or on a permanent or reconnect failure, the page
shows `Availability could not be loaded` while the host sees the calendar's sync
error in Settings → Calendar and the calendar view. The logs `refusing booking
availability` and `offering booking availability from a calendar whose sync is
failing`, under the `scheduling.busy_time` span, carry `calendar_id`,
`email_link_id` and `reason`.

The standalone Calendar view has a left navigation sidebar. The `New` menu
above the mini calendar offers `Event`, feature-gated `Call`, and `Booking link`.
An icon-only shortcut in the `Upcoming events` header opens the
availability dialog. Start/end times reuse the event composer's time selectors:
editable clock options on desktop and inline clock wheels on phone. The weekend
switch sits above copy ranges that wrap on narrow screens. The dialog checks
all ranges using one
calendar-occurrence query; ranges without free time are disabled, show an X
instead of the copy icon, and retain a reason tooltip that can receive keyboard
focus.
Copying rechecks the occurrences and current time, so changes since opening do
not enter the copied text. The option keeps its width while a left spinner and
`Copying…` crossfade to `Copied` with a green check icon; the button keeps its
neutral styling. Reduced-motion preferences skip the crossfade and spin.
The main `Upcoming events` list and the `Calendars` section follow. Each desktop
section (Tasks, Booking links, Upcoming events, Calendars) and each account and
`Team out of office` group remembers whether it is folded, per account, across
reloads; the phone navigation drawer has no folded sections. Connected accounts
start expanded, with trailing disclosure buttons and animated collapse. Their
calendar rows nest beneath them using the shared sidebar branch and rail, with
visibility checkboxes before the swatch and label. Account and individual-calendar
visibility remain separate; a single connected calendar is still listed.
`Team out of office` is a feature-gated main row inside Calendars, not a separate
section. It starts collapsed, with member-calendar visibility controls nested
beneath it. Its parent checkbox toggles the chosen overlays without resetting member
choices. At most five chosen members appear inline, prioritizing the selected event's
member. Configure reuses the assignee people picker, with full-width search,
selected-first ordering when opened, stable row positions while toggling, a
checkbox drawn on every row, and the same keyboard and phone-sheet behavior.
**Select all** and **Reset** sit above its search, which the desktop popover
focuses on open; Reset forgets the saved choice, so the default follows the team. On desktop picks apply at once; the
phone sheet keeps them as a draft until Done, and Cancel or Escape discards
them. Choices persist per viewer/team; a new
team defaults to five alphabetical teammates, or all for a smaller team. Folding
does not change visibility. Account, Calendars, and team disclosures persist per
user. With no chosen teammates, only the Team row and Configure remain; upcoming
content appears only for a nonempty selection. Hiding a member closes its selected
grid card without clearing saved pin intent.
The left-aligned
`Settings` control with a gear icon fills the sidebar footer; booking management
lives in the sidebar's `Booking links` section.
On a tablet the footer adds `--mobile-content-inset-bottom` to its padding, so
`Settings` sits above the floating dock instead of under it.
An account checkbox toggles its calendars together in one update. The checkbox
responds immediately; Upcoming events filters hidden sources, while each grid
page refreshes on deferred tasks rather than re-rendering all pages during the click.
The sidebar can be resized or collapsed on desktop; in narrow desktop panes
it opens over the grid. Phones use the shell's left navigation drawer.

`Upcoming events` uses the existing main sidebar component and progressive
upcoming-event source. It includes meetings in progress and preserves event
selection, calendar colors, Join actions, and loading/error states. Hidden
calendars, cancelled events, and declined invitations are omitted.
The phone header has four separate islands: the shell's menu toggle, month and
caret, Today, and circular Search. There is no large title beneath them. The menu
opens the same shell `NavigationSheet` used by Email, with Calendar in the fixed
header and Agenda, Day, 3 days, Week, and Month below; Agenda is text-only, not a
second hamburger. A choice closes the drawer. Calendars are grouped by account, with
standard visibility checkboxes beside color swatches; hold a calendar for its color and **Show only this
calendar**. With `enable-calendar-tasks`, `Tasks` (the same rows as the desktop
section) follows the views, above Calendars. Booking links lists enabled links, copy
actions, New, Copy availability, and Manage booking links. Mini-month, New event, upcoming events, routines,
tutorials, and connection promotions remain desktop-only sidebar content.
Settings stays in a fixed rounded group below the scrolling drawer list. Both
scroll edges use the shared fades. Settings opens `/app/calendar/settings`, with
Back and title islands and Display, Accounts, Availability, and Preferences groups.
It reuses the existing preference stores and mutations. Week start, time format,
and teammate-sharing choices expand inline below their field, not in popovers
or separate sheets. Availability times use the same inline clock wheels as the
new-event drawer. Busy calendars remains a page within Settings; Back returns to
the main Settings page. Back from Settings returns to the previous Calendar period. Its
native `view-calendar-settings` route also supports direct links without treating
settings as a calendar period. On desktop, inline previews retain their host's chrome.

With `enable-calendar-time-zone-setting` enabled (on in dev), **Settings →
Calendar** has a **Time zone** section after the connected calendars: **Your
time zone** (the shared `TimezoneSelect` on desktop, which opens by click or
key on the current zone, highlighted and in view; its search highlights the
best match so Enter picks it, the arrows move the highlight and Escape
closes without a change; a `PickerSheet` zone list on touch; both search
with `searchTimeZones`, which reads abbreviations such as EST and IST, names
such as Eastern, and cities without their accents) and the switch
**Ask when this device is in another time zone**. The
calendar view's phone Settings page has the same two rows in a **Time zone**
group after Display. The value is the server's answer (`GET /time-zone` on the
calendar service): the zone the person picked, else their primary calendar's.
It is Macro's own and never changes a Google or Outlook calendar's zone. While
the server knows no zone at all, the app stores the device's zone once without
asking. Otherwise, while the device's zone (`Intl` `resolvedOptions().timeZone`,
compared by IANA name, never by offset) differs and the switch is on, a
persistent prompt (`CalendarTimeZonePrompt`, globe icon) offers **Use
<place> time** or **Not now**; Not now hides it on that device until its zone
changes. The grid keeps the device's zone. A new event's composer starts in the
person's zone: a slot picked on the grid keeps its moment and its clock times
are rewritten in that zone, and the zone control names the place beside the
abbreviation (`New York (EST)`) whenever it is not the device's zone. The
control and Command K's event draft re-read the device's zone when it changes
(`createDeviceTimeZone`), so the place appears or goes as the device moves. New
routine schedules and routine drafts default to the same zone. With the flag
off nothing here shows and every default stays the device's. To see the
prompt, emulate another device zone (CDP `Emulation.setTimezoneOverride`) in
your own browser context and reload.

With `enable-calendar-team-sharing` enabled, **Settings → Calendar** also has
**Team sharing**: one `Share with teammates` row whose select offers
`Busy blocks` (the default), `Event details`, and `Nothing`, with a one-line
description of the current choice under the label. A new choice shows at once
and saves in the background; a failed save restores the previous choice and
shows a toast. Neither it nor the Busy switches return to a loading state
after a change, including when the server's `team_sharing_changed` push arrives.
These are Macro read permissions. They do not change Google Calendar ACLs,
invite teammates to meetings, or let teammates edit, RSVP, or manage reminders.
The sharing choice covers every currently authorized calendar synced to Macro.
Private/confidential events only expose generic time blocks. `Busy blocks`
gives teammates busy time (team availability: the agent tool and the phone
composer's People busy marks) and untitled blocks in `Team out of office`.
`Event details` adds out-of-office titles there and non-private event details
through `GET /calendar-events/team` (the SDK's `calendar.teamPage`), which no
screen reads. `Nothing` leaves the user out of all of them. The option
descriptions say this; keep them true when a level's reach changes.

Which calendars count toward the user's availability is the **Busy** switch on
each Connected calendars row (above); the team settings have no list of their
own. Meetings the user is in also contribute, by the same rule.

Teammates' shared events do not render on the grid; `Team out of office` is the
only teammate overlay. Replacing a login session clears team data and open
teammate details before the new identity loads. Legacy out-of-office rows are
read-only status displays and do not claim that every absence blocks availability.

The `GetTeamAvailability` AI tool (and, in code mode, `macro.calendar.teamAvailability`
over `POST /calendar-events/team/availability`) checks the requester together with the selected
teammates. It reports confirmed free windows only when every participant has
complete availability coverage. Hidden, disconnected, stale, or incomplete
calendars are reported as unknown, never free. Busy blocks contain no event
titles or private event metadata.

The desktop Calendar header uses one navigation-first row with existing 32px
controls. Previous/next and Today precede the month title on the left; view tabs
and New stay on the right. The hidden sidebar's toggle leads the same row.
The header measures its own controls in both the full calendar and Home preview,
restoring labels whenever they fit. It collapses Search to its expanding icon,
view tabs to a menu, and New to + before shortening the month title, then
tightens the spacing between controls before dropping the year. Today keeps its
label until the narrowest fallback, where it uses the phone's calendar icon with
the current date, never a bare number. Its accessible name stays Today; the
Go to today tooltip and shortcut remain unchanged. These decisions follow
content fit, not fixed pane breakpoints, so a label a pane drops stays dropped
in every narrower pane.
The title keeps the width of the year's longest month at each length, so paging
between months never changes which labels fit or moves the grid. When even the
shortest labels don't fit, the view menu, New and Search wrap to a second row
that ends at the right edge. The loading header collapses the same labels,
Search included, so it shows the same title and rows.
Booking links remain in the sidebar. Search adds no lane while its feature flag
is off. When its inline field fits, Search stays expanded in the same row.
Click Search or press Cmd/Ctrl+F to expand and focus the wider inline search field.
The field slides out with a short width transition and focuses immediately.
The results popup stays hidden, letting clicks through to the controls under
it, until the field contains non-whitespace text, then fades and slides in once
expansion is nearly complete. Clearing the field
hides the popup without collapsing search. Reduced-motion preferences skip
both transitions.
Close search, Escape, selecting a result, or clicking outside collapses it back
to the icon without clearing the query. Activating a period control also
collapses search after the action runs. Escape and Close restore focus to the
Search button. The expanded field exposes Filters and, after typing, the
icon-only Exact-match toggle. The filter button stays before Close. The filter
menu opens below the button, aligned to its right edge: Search in is
single-select, while Status, Organizer, and Attendee allow multiple values.
Organizer and Attendee virtualize a bounded contact window, using shared
name/email matching. Matching selected values stay pinned independently of the
page; their labels resolve through explicit email lookup, including cached
point reads offline. Unknown or external selections keep their email labels.
Scrolling to the end lists the next contacts below without clearing selections.
An empty page reads on until a page matches or the directory ends; partial/offline caches are labeled
rather than claiming no contacts exist. Adding a valid email clears the contact
search. Typing keeps focus in the input as async rows arrive, and ArrowDown moves
into the checkbox rows. Filter selections apply immediately, and only these filters
mark the filter button, not Exact mode. The calendar search page shows a
hint while its field is empty; both it and the header search search from the
first character, as every search does; searches show skeleton rows while loading. Empty results show an illustrated empty state. Result titles show a calendar-color
swatch when the event is loaded in the visible range, falling back to the
default calendar color otherwise. A result shows its location after the
date/time when available. Each result offers at most one rounded Join action:
matching occurrence content takes precedence over series metadata. Macro links
use a neutral button, Google Meet uses a solid blue button in light mode and a
subtle blue button in dark mode, and other conference links use a neutral button.
All Join buttons use a camera icon. Generated Macro invitation paragraphs are
hidden from event descriptions. Google Meet URLs in an event's location or
description also supply Join actions. Recurring results wait for matching
occurrence details before showing Join. Selecting a result preserves the search
text. Availability lives in the desktop sidebar's Upcoming events header and
in the mobile header.

Desktop navigation, title, view selection, and New occupy one row. The sidebar
toggle leads it when hidden, and Booking links live below the sidebar mini calendar.
The month title opens a 296px picker with 36px month/year choices and the shared
selected fill. Y focuses Go to date, and Escape restores the title's focus.
The same pane-width collapse order applies to inline previews and the workspace.
When search is enabled, resizing retains its mounted field and query. With search
disabled, no placeholder lane takes space. The loading skeleton matches this
single-row desktop geometry.
Touch devices use separate shell menu, month selector, Today, and Search islands.
Search opens `/app/calendar/search` as a full page, with Back and an initially
focused, full-width search field below its header island and safe area, padded
horizontally to match the content. It reuses the same filters, debounced query,
loading/error states, result actions, and read-only out-of-range preview as the
desktop popover. The shared empty state centers in the remaining space and offers
Create event (using the entered query as title) and Clear search. Results are full-width
rows. Back restores the previous calendar view, date, and grid scroll or Agenda day offset. Direct phone links
fall back to the preferred Calendar view; desktop links return to Calendar,
whose header retains its popover search. The right island has no separate
create or call buttons.
The desktop sidebar has no search of its own; event search is the header's
`Search events`. Its mini calendar has no event dots or occurrence reads;
today, selection, and the visible range remain marked on desktop and phone.
Its mini calendar browses months independently of the main grid:
month arrows, the month picker, and keyboard focus changes do not move the main
calendar. Selecting a day navigates the main calendar without closing the narrow
layout's navigation overlay. Main calendar navigation updates the mini calendar's
selected day and week highlight without resetting the month being browsed.
When browsing from a month's last day to a shorter month, keyboard focus stays
on the shorter month's last day so Tab and arrow-key navigation remain usable.

The app rail's Calendar menu continues to show active Quick Calls above upcoming
events (including ones in progress), whether or not they have call links.
The active area is hidden when no calls are active. Upcoming event rows show a
calendar color swatch, the name, and the time; click one to open its details and
highlight the active row.
An event with a call link shows `Join` while it is in progress. Upcoming events
follow today's date even when you browse another week; hidden calendars,
cancelled events, and invitations you declined are omitted.
`New Call` opens `/app/meet/new` without creating a meeting. The `Invite Teammates`
button above `Start call` opens the task assignee picker with name search, profile
pictures and multiple selections, without bots or external contacts. The closed
button shows up to three stacked selected profile pictures and the total teammate
count; hover shows selected names, and reopening keeps the same selections. Selection
stays local until `Start call` creates the Quick Call, connects the creator, and
rings selected teammates. Microphone and camera are not shared before starting.
If invitations fail after connecting, `Retry invites` sends them again without
creating another call. Shared-link join screens do not show the teammate picker.
On desktop, incoming invitations appear in the incoming call stack at the top of
the window (the same stack as ringing channel calls; see
[Calls](calls.md#incoming-call-banners)) with the caller's profile picture and
name, `Calling you`, and `Decline` and `Join` buttons, and a bar along the
card's top edge showing the time remaining before the 30-second dismissal
deadline. On touch devices they appear in a card at the bottom left with the
meeting name, the caller, a seconds counter and the same buttons. Both stay
visible across app pages, including call setup, hidden sidebars and narrow
splits.
`Join` opens call setup; `Decline` stops ringing across the
recipient's tabs. Unanswered invitations disappear and stop ringing after 30 seconds.
Declining or timing out does not remove an invited live call from Channels `Live`.
The list updates as calls end and new calls start. Calls from other conferencing
providers open their own join links. A failed upcoming-list request has a `Retry`
action and does not prevent creating a call.
Working locations (such as `Office` or `Home`) stay on the calendar grid but are
excluded from Upcoming events, including both all-day and hourly locations.
Events require connecting a Google account (`Connect calendar`). The
`Calendar settings` (gear) menu has an `Accounts`
section listing each connected account with a per-account `Enable` (grant calendar),
`Reconnect` (expired Google authorization, with or without calendar access, as
the calendar view says), or `Turn off` action, plus
`Connect another account` to connect a new Google account
(email + calendar; the item and the account chooser both say the email
and calendar connect together). Calendar's entry points (this item, the setup
banner's `Connect calendar`, Settings → Calendar's `Connect account`, the
sidebar card, the phone sidebar's Calendars `+`, Booking links, an invitation
card and an agent's event draft) title the chooser `Connect calendar` when
they open it. Booking links, an invitation card's `Connect calendar` (shown
when the viewer has no calendar) and an agent draft's (shown when its
requested calendar's account is gone) open it only to connect a new account,
and go straight to the consent of the viewer's own inbox without working
calendar access (`useConnectCalendar`). A draft's `Reconnect calendar` (shown
when its requested calendar's inbox lost access) goes straight to that inbox's
consent. A draft whose viewer has no calendar to write to, no inbox holding
the requested calendar and no inbox still discovering its first calendars
reads `Connect a calendar to create this event.` beside `Connect calendar`
rather than asking them to wait for a sync. Every other
entry point, the universal composer's Connect Google included, titles it
`Connect email`. A Google consent that leaves the email
permissions unchecked connects nothing: the callback returns to the calendar
with a persistent `Email access required` prompt whose `Try again` reopens
`Connect email` asking for the same permissions. The auth service also tries
to revoke the partial grant at Google, unless an inbox for that address still
works on it; when the revocation succeeds, Google lists every permission again
on the retry instead of folding the earlier calendar grant into an "already
has some access" notice.

`Turn off` keeps its confirmation open with `Turning off…` until removal finishes;
re-enabling is not offered while the old calendar is still being deleted. Closing
the confirmation with Escape, Cancel, or a click outside gives the keyboard back:
Settings → Calendar's Disconnect, Settings → Email's turn-off button, the phone
page's Turn off, and the calendar view's Calendar settings menu button
(`CalendarSettingsDropdown` passes its trigger through `returnFocus` because the
menu item unmounts when the menu closes). Callers open it from a signal, so on
desktop Kobalte has no trigger to return focus to and the dialog restores focus
to `returnFocus` or whatever held focus when it opened. Reconnecting
an inbox that used calendar requests email and calendar together, while an explicit
calendar opt-out remains off during an email-only reconnect. Per-inbox actions
preselect that Google account. The consent callback explains that it is finishing
the connection, provides `Back to app`, and restores the previous layout on completion.
It applies the grant even if the old inbox list is still loading.

An AI event draft shows and edits its times in the zone the agent gave it, or
the person's own when it gave none, as the composer does a new event (a time in
that zone's repeated daylight-saving hour stays in the device's zone): a device
in another zone still reads the agent's noon New York as noon New York, with
its repeat rule's weekday there, and creating it keeps the agent's zone unless
the person changed it.

An AI event draft defaults to the primary inbox's primary calendar. If that calendar
is disconnected or still syncing, the draft offers reconnection or an explicit
calendar choice and disables submission until a usable calendar is selected. It
does not silently send the invitation from another connected inbox. While the
viewer has no calendar to write to, the draft has no calendar row, its preview
asks for none, and its notice drops `or choose another calendar` (`Reconnect
it.`, `Wait for it to sync.`); the row comes back with the first writable
calendar.
Failed calendar or account queries show `Could not load your calendars.` with
`Try again`, rather than offering consent or presenting the failure as backfill.

`New event` opens the calendar composer with an All day switch in its date group.
The call row offers Macro call and the account's supported provider, plus No
meeting link; new events use the remembered supported choice or Macro call.
Keeping Macro call creates the call together with the event in one save, so the
invitation attendees receive already carries the link; if the call cannot be
created, nothing is saved and `Failed to create event` shows. Selecting
`Google Meet` or `No meeting link` skips the Macro call. Out-of-office entries do
not create calls. There is no separate call toggle or Scheduled Call menu option.
All-day events get an untimed call link, so setup does not display a misleading midnight time.
Adding a call to an existing event attaches it after the update; a failed
attachment keeps the composer open with a retry message, and Save reuses the same
call instead of creating duplicates. The invitation includes
the call link in its description and, when no location was entered, its location.
Event details show the shared two-line provider row with the saved URL and
separate Copy and Join actions; editing shows Copy alone.
Day-view chips, which show an event's location under its time on desktop and phone,
leave out a location that is only the call link and keep a location typed beside it.
Editing or rescheduling an owned event retains and updates its selected Macro call.
Selecting `Macro call` on an owned editable event without one adds a call on save;
choosing another option removes its generated Macro link from the invitation.
Removing the link or deleting the calendar event does not revoke the reusable call.
The AI's `CreateCalendarEvent` composer (chat, agent sessions, channel review cards)
offers the same selector; `Macro call` there maps to
the tool's `addMacroCall`, and the call is created when the tool executes, before the
event is written, so the single invitation already carries the link. The MCP server
and channel bot accept `addMacroCall` directly. `addMacroCall` and `addGoogleMeet`
are mutually exclusive, and out-of-office entries accept neither.
An existing event switches to a Macro call without being recreated:
`UpdateCalendarEvent`'s `addMacroCall` and the SDK's `event.update({ macroCall: true })`
send `macroCall` on the update route, which writes the join link and removes the
Google Meet in one update. An event already holding a Macro call keeps it, and an
Outlook event's Teams meeting cannot be removed this way.

Drag the Upcoming events or Calendars heading to reorder sidebar sections
locally. Their order survives reloads per account; the mini calendar and footer
controls stay fixed. The Team out of office row remains inside Calendars.
Connected accounts use a trailing caret plus an account-address checkbox that
toggles all calendars together. Their children use the shared nested branch,
with a color dot, name, and individual checkbox. Accounts start expanded;
account and team disclosure choices survive reloads.
Subscription calendars (Google holidays and birthdays, calendars added by URL, Outlook
web subscriptions) carry a small RSS icon named `Subscription calendar` after their name:
here, in Settings → Calendar, and on the phone navigation drawer's calendar rows and
Busy calendars page. A calendar whose sync has been failing persistently carries a small
warning icon whose tooltip shows `Sync failed: <provider error>`, Settings → Calendar's
wording. Phones and tablets use the phone navigation drawer instead of this sidebar;
touch has no hover, so its calendar rows show the same warning icon with
`Sync failed: <provider error>` written under the name (the row grows to fit). The
account keeps syncing its other calendars when the error affects only one.
Outlook shows a retry warning after three consecutive failures and clears it
on the next successful step, even during a long import. A temporary failure
leaves the account status alone.
After ten Google request-limit deferrals without progress, unfinished calendars
show **Sync failed** in Settings. Macro retries after an hour, then daily if sync stalls again.
A successful sync clears the warning. An inbox that needs
authorization offers **Reconnect** even if its calendar permissions still
look valid.
A calendar's color dot is its own button beside the checkbox and opens the same
color picker as Settings → Calendar (`Color for <name> (<address>)`); the checkbox
and the name still show or hide the calendar. The choice recolors the calendar's
events on the grid, in Month, Agenda and Upcoming, in event details and search, in
the event composer's calendar swatch and the agent's draft preview, all read through
`useCalendarSources`.
The phone navigation drawer uses plain account captions and calendar rows rather
than the old header-gear settings sheet. Visibility still writes the same
browser-local calendar preferences. Its Team section has the Out of office
checkbox and Configure, which shows how many teammates are chosen and opens
the teammate picker's phone sheet (`useTeamOooMemberChoice`, shared with the
desktop sidebar). A long press on a calendar row opens its
options, whose Color row is the same picker and saves the same account color as
the sidebar's dot (Reset is offered once the account holds a color for it). The separate Settings page contains display
preferences, account consent actions, availability hours and busy calendars, next
meeting countdown, and flag-gated team sharing. The Settings page places its cards
at Layer depth 2 over the page surface in both themes, including the busy-calendar subpage.
Its Back action uses the shared circular mobile-header control. Cards use the
32px radius token and consistent 8px vertical row padding, including account
connection actions and the Busy calendars drill-in, and every row starts on one
left edge with its first word or icon: a choice's label, Connect another
account's plus icon, each busy calendar's checkbox. A row that is one button is
a `CalendarSettingsButtonRow`, never a button inside a `CalendarSettingsRow`,
whose padding would add to the button's, and its inset follows the root font
size as the other rows' does. While a persistent prompt
such as Enable notifications shows, both pages leave room under their last row
for it, so that row scrolls above the prompt instead of sitting under it.

On desktop, clicking or dragging empty grid time opens the event composer.
While an event's details are open, a press on empty grid time closes them and
does not start a new event; the next press creates one. The same holds for an
open menu or popover beside the grid (Booking links, New, the month picker,
the view switcher, settings, search), and for Add guests or Forward invitation
open inside event details: that press closes the editor, the next closes the
details. With a picker open in the event composer (date, start or end time,
time zone, guests), it closes only the picker and leaves the draft's dates
alone. Clicking another
event switches the open details.
Desktop event details stay inside the visible calendar grid, including Home
previews and narrow splits. They overlap wide Day-view events when needed and
shrink to fit the pane; long details scroll while the RSVP row stays visible.
As in Google Calendar, the popover opens beside the event, aligned with its top,
and switches only between the right and left side; when it doesn't fit below,
it slides up to stay in the window instead of opening above the event. Sections
that load after it opens (join requests) therefore never move it
from below the event to above it. Check placement with an event low in a tall
window, a short window, and a pending join request.
The `Add guests` and `Forward invitation` editors in the attendees header open
below their button, right-aligned with it, and move above it when they don't
fit below, including when the picker's suggestions arrive after the editor
opens; when neither side has room they slide over the button to stay in the
window. The picker, the people chosen and the send button stay visible at every
event position and window height. Long guest addresses wrap inside the popover
and the phone drawer. Clicking empty time with an editor open closes the
editor. The next click closes the details, and the third starts an event.

In 1100–1920px windows, the desktop header shows the whole month and year on one
row whether the sidebar is open or closed. Paging through a year in a narrow
pane keeps the header height and grid position stable. The loading skeleton
shows the header's title and uses the same number of rows within 8px of the
breakpoint. An open Search in a one-row pane hides the controls it covers.

The `New event` composer (also opened by dragging a range on the grid) has an `Event kind`
pill choosing between `Event` and `Out of office`. Picking `Out of office` hides the guests,
conferencing, and location pills and the description field (Google rejects them on this
type), forces a timed (not all-day) range, restricts the calendar
pill to primary calendars, and shows a `Decline meetings` pill (`Don't decline meetings` /
`Decline new meetings` / `Decline all meetings`) plus, when declining, an optional
`Decline message` pill; a warning note discloses the away/auto-decline effect before saving.
When editing an existing event the kind is read-only (Google treats it as immutable), and an
out-of-office event's decline settings can still be changed — they read as unset because the
provider does not report the stored ones. Timed and all-day event blocks retain the
existing rich, opaque calendar-colour fills and dark text. Unanswered and tentative
invitations use the existing softer fill; declined events are muted and struck
through. Selected events use the existing solid accent fill. Drafts have a dashed
edge. Month-view timed events
keep their compact dot treatment. Out-of-office details show an `Out of office` line under
the schedule. The details' calendar row names the calendar the event is on. A primary
calendar reads as its inbox address, as in the calendar pickers, because Outlook names an
account's default calendar `Calendar`. Other calendars show their name.
An event that Google carries on several of an account's calendars (a shared calendar's
re-import of a member's own event, for example) renders as one chip, not one per calendar:
the details popover's color square shows its calendars. The chip shows the title, color, and
editability of the first shown copy in primary-first order — hiding the primary calendar
switches the chip to the shared copy, hiding every one of its calendars hides the chip.
Reminders, guests, and conferencing always show and follow the primary copy, since that is
the copy Macro's alerts fire from and whose guest list and join link Macro records, and the
editor only lets them be changed there. Answering an invitation likewise addresses the
primary copy. The details popover and the editor act on the displayed copy, so editing or
deleting it targets that calendar's event at Google.
Someone invited to only some occurrences of a Google series sees just those occurrences, and
their answer, with either scope, goes to the occurrences they were invited to. To verify, invite
a test account to one occurrence of a weekly series: after its next sync the occurrence shows,
answering it keeps it, and removing the guest or deleting the series removes it.
When changing only a reminder in the event editor, choose `All events` to apply it
to the recurring series or `This event` for one occurrence. Saving preserves the
existing dates, time zone, title, location, description, and repeat rule unless those controls
changed. To verify, open a later occurrence of an event you were invited to,
change the reminder, and inspect the PATCH: it should include only `reminders`
plus the calendar and scope identifiers. Also verify that intentional edits to
the start, end, all-day setting, title, location, description, or repeat rule are still sent
by the organizer or a guest the organizer lets modify the event.
Test reminder removal as well as changing its time, including a series whose stored
rule contains `INTERVAL=1`, `WKST`, differently ordered weekdays, or a precise `UNTIL`:
an untouched rule must not be reformatted and included in a reminder-only PATCH.
A weekly rule without `BYDAY` repeats on the start's weekday: plain `FREQ=WEEKLY` opens on the
`Weekly on <day>` preset, and one with an end (such as `COUNT=3`) opens `Custom` with that day
selected, since the presets never end. Either is saved as written while untouched; moving the
start to another weekday keeps a custom rule on the day the editor shows. Event details (desktop
popover and phone drawer) and Forward by email's summary name the day too (`Weekly on Saturday ·
3 occurrences`), read from the occurrence's original slot in the event's own time zone.
The edit composer (desktop and phone) words a timed series in its clock's days the same way,
from the same slot: a Thursday 22:00 New York series on a UTC device opens on `Weekly on
Friday` and its custom day chips are Fridays. A save that keeps the series' time keeps its zone,
so the weekdays go back into it (`Weekly on Friday` saves `BYDAY=TH`). A monthly nth weekday,
every rule when the day shift changes over the year, and the unchanged month-day option stay in
the event's days with its zone named (`Monthly on the third Thursday (Eastern Time)`, `Custom:
Monthly on the 28th (Eastern Time) (unchanged)`). A save that moves the start or end, turns the
series all-day, or follows a zone picked in the composer moves it into the composer's zone: the
form drops the conversion and the zone names and saves the rule as it then reads (`Weekly on
Friday` saves `BYDAY=FR`, timed in UTC). The desktop custom repeat dialog holds the composer's
clock while it is open, as the phone page does.
Each guest in event details (desktop popover and phone drawer) shows their name with their
address on a muted line under it, as the user card shows a person, followed by `Organizer` or
`Optional` and any comment; the viewer's own row (`(you)`) does too, which tells their inboxes
apart. A guest Macro has no name for (no Macro profile or email contact) shows the address
once, as the name. The address wraps instead of truncating in a narrow popover or on a phone
(the event details browser regression's `?addresses=long`).
The `Organizer` row under the calendar row, shown when someone other than the calendar
organizes the event, adds the organizer's address the same way. Teammates' read-only event
details (`Shared in Macro · Read only`) list guests by provider name, or by address when there
is none.
As in Google Calendar, the guests row of the details popover (a bottom sheet on phones)
carries `Copy guest emails` and `Email guests` icon buttons, both hidden when you are the
only guest (always so on a snapshot). Copying puts every guest's address on the clipboard,
comma-separated; it is hidden too while the organizer hides the guest list, which your copy
does not hold. Emailing opens a new email from the open copy's inbox addressed to every
guest but you, with the event title as its subject (as `Forward by email` fills it in) — in a split
beside the calendar on desktop, as the full-screen composer on touch devices, in its own
composer even when another one is open. Deleting an event asks first, and says guests will be
notified only when someone besides you is on it.
Guest pickers in event creation/editing, invitations/forwarding and AI drafts use
paged personal suggestions. Type to find contacts outside the first page; scrolling
to the end of the list, or PageDown on desktop, lists the next page below the
earlier ones, and a failed page offers Retry options. Selected guests, their supplied/chosen
names and custom addresses survive searches and paging. Known event guests are
scoped extras, not personal-directory membership. Add-only editors exclude current
and newly added guests case-insensitively without changing their stored address
representation. Typing a complete custom address and pressing Enter selects its
Add row, never a stale result or another person's display-name alias. Existing read-only, hidden
list, optional-attendee and recurring-event permissions are unchanged.

With the `enable-calendar-guest-invites` flag on, a third icon button, `Add guests`, shows
whenever the event's `viewerCan.inviteGuests` allows it, including for a guest whose
organizer lets guests invite. It opens an editor anchored to the button (on phones, a bottom
sheet stacked over the dimmed event details, showing one bright handle; a tap on the dimmed details closes only this sheet and presses nothing under it): the current guests are listed under `Invited` without a remove control, the picker
adds people, each new guest has an `Optional` checkbox, a recurring event offers `This
event` / `All events` (`All events` by default, like the editor's recurring edits), and
`Send invitations` (or Cmd/Ctrl+Enter) sends them; Escape closes. The new guests appear at
once as unanswered and a toast confirms the invitation once the provider accepts it. A
guest who may not invite gets no button; instead the guest list opens with `Only the
organizer can invite guests.`, and the same happens after the
provider refuses an invitation. In the event editor, the organizer edits guests as before,
while a guest who may invite gets an add-only guests pill whose additions are sent as an
invitation on save (other edits are saved first); a guest who may not invite keeps a
read-only pill that explains why. A guest on an event whose organizer hides the guest list
may not invite either (`viewerCan.inviteGuests` is false; the route answers 403
`guest_list_hidden`), since that guest's copy lists only themselves and perhaps the organizer:
the guests row reads `Guest list hidden` instead of a count (the editor names the guests the
copy lists and notes `Guest list hidden` under its guests field), and when the organizer does let guests invite, the explanation reads `Guests
cannot be added while the organizer hides the guest list.` instead. To check the refusal
states without a Google account, answer `POST /events/{id}/guests` with HTTP 403 and code
`guests_cannot_invite` or `guest_list_hidden`; each switches the guest list to its own
explanation and toast.
In each of those cases (inviting off, a hidden guest list, an Outlook guest copy, and after
a refusal), the `enable-calendar-invitation-forward` flag (on in dev, with no PostHog flag
yet, so off in production) puts `Forward invitation` (a paper-plane icon) where `Add guests`
would be, whether or not guest invites are on, and the explanation goes on: `You can forward the invitation instead. The people
you send it to get the event by email but won't be on the guest list.` It opens
the same add-only editor (current guests under `Invited`, the picker placeholder
reads `Forward to…` and adds people listed as
`Forward to`), says `They'll get the event by email but won't appear in the guest list.`,
and `Forward` (or Cmd/Ctrl+Enter) sends; there is no Optional box or occurrence
choice, since the forward always carries the whole series. It posts
`POST /email/calendar-events/{event_id}/forward` with the recipients and `Forward by
email`'s summary as the body; email-service sends it from the own or linked inbox holding the copy, and
the server decides what it is from the stored copy, ending the body with the matching note:
- Google's private copy (`privateCopy` in the stored Google payload) of an invitation whose
  organizer is outside Google, such as Exchange (Google stores every such invitation that
  way and reports it as `guestsCanInviteOthers: false`): a real invitation, as Google's own
  Add guests sends there. The message's calendar body is `METHOD:REQUEST` with the original
  organizer and the recipients (only them) as attendees, an `invite.ics` copy is attached,
  and the email goes to the recipients and the organizer, as Google addresses its own.
  Recipients get Yes / Maybe / No in Gmail and Outlook and their answers go to the
  organizer; the forwarder's own copy and answer are untouched. The note reads `This
  invitation was forwarded to you. Your answer goes to the organizer.`
- Anything else, notably a Google organizer who turned inviting off, and whenever the
  evidence is missing (an Outlook copy, a snapshot, a private copy whose UID ends in
  `@google.com`, which is an imported Google meeting, an organizer Macro cannot name, or a
  source synced before Macro kept Google's whole payload): the event's `.ics`
  (`METHOD:PUBLISH`, no guests) attached, so recipients can add the event to their calendar
  and nothing reaches the organizer or the guest list. The note reads `This invitation was
  forwarded to you. Add the event to your calendar from the attached file. You won't be on
  the organizer's guest list.`

Both carry the join link, unlike `Download .ics` and channel shares: a Macro call's
`Join Macro call` line and location stay, and the copy's Meet, Teams or Zoom link is added as
a `Join with Google Meet: <url>` (or `Join the Microsoft Teams meeting`, `Join the meeting`)
line unless the description already shows it, plus `CONFERENCE` (and, for Meet,
`X-GOOGLE-CONFERENCE`). The toast reads `Invitation forwarded to <name>` (or `to N
people`) once the send is accepted; a failure reads `Could not forward the invitation`, with
`Retry` unless the server refused the recipients (400 `invalid_recipients`, whose reason
shows instead). The editor offers a labelled `Forward invitation` button with its
icon on the footer's left, only for eligible edits. Event details keep the compact
forward action in the attendees header. Event details stay open while the forward
editor is open, as they do for `Add guests`. Snapshots, cancelled events, read-only
copies and team projections offer nothing. To check the toasts without sending mail, answer
the route with 202 `{messageId, threadId}`, or with 502 `send_failed` or 400
`invalid_recipients`.
An event that reached several connected inboxes shows one chip per inbox (overlapping;
tell them apart by calendar color), and each copy answers only for its own inbox: a
guest copy stays a guest copy, marked `(you)` on that inbox's row alone, even when
another connected inbox organizes the event. An inbox linked under the main account (`macro_user_links`) follows the same per-copy rule for `(you)`, `Going?`, `Email guests`, `Forward by email` and `Forward invitation`, acting with the linked inbox's address (main to linked only; guest-list editing stays direct-owner/organizer-only). An Outlook guest copy never offers `Add
guests` (Outlook lets only the organizer change a meeting) and shows the same
explanation; an Outlook organizer adds guests like a Google one. The organizer's row on an
Outlook event shows `Accepted`, as on Google, although Microsoft lists the organizer as not
having answered. Microsoft refuses an organizer's answer, so an Outlook organizer gets no
`Going?` footer (`viewerCan.rsvp` is false), while a Google organizer listed on an event with other guests does; an organizer's own event with no other guests gets none.
A guest the organizer does not let modify the event (`viewerCan.editDetails` false while
`viewerCan.rsvp` is true) opens an editor whose date/time, all-day, title, description,
repeat, conferencing and location controls are disabled, each with the tooltip `Only the
organizer can change this event.`; the same line shows under the pills, which is all a
touch device shows. The event kind and calendar pills, which on any other edit open their one
value as a list, are disabled too. Disabled pills, the date and time pills included, are
dimmed and show no hover; the All day switch is dimmed too. Notifications stay editable and Save sends only `reminders` (plus any
invitation). An editor already open when the organizer turns modifying off follows the
guest's copy once it syncs: the same fields lock, return to the event's own (keeping
notification and guest changes) and a toast shows the line. That guest cannot drag or resize
the event on the grid either. Someone
neither organizing nor invited, such as a delegate on a shared calendar, keeps what their
calendar access allows. The update refuses a detail change from such a guest with 403
`guests_cannot_modify` (fields resent at their stored value are ignored, so the agent can
pass them); the editor then shows the line in a toast, locks its details and returns them to
the event's own (title, time, repeat, location and description, keeping notification and guest
changes), so it never holds a change it cannot save, and a refused drag snaps back with the same
toast. A locked description refuses typing, like the other locked fields. The refusal covers a stale `viewerCan`, an event the
viewer still sees as editable after the organizer turned modifying off, so check it without a
Google account on an event whose `viewerCan.editDetails` is still true, the only case where
the editor sends a detail change at all: answer `PATCH /events/{id}` with HTTP 403 and code
`guests_cannot_modify`, or the GraphQL `updateCalendarEvent` mutation with an error whose
`extensions.code` is `guests_cannot_modify`.
With the `enable-calendar-guest-invites` flag on, the organizer sets what guests may do in the
composer's `Guest permissions` section, below its fields on desktop and phones:
`Modify event`, `Invite others` and `See guest list`, in Google Calendar's order, with Google's
defaults (invite others and see the guest list) preselected on a new event and the stored
`guestPolicy` on an edit. As in Google, checking `Modify event` also checks `Invite others` and
locks it. The row shows on a new event and on an edit whose `viewerCan.setGuestPolicy` is true,
on Google calendars only (the calendar's `capabilities.guestPolicy`); Outlook calendars and
out-of-office events have none. While a recurring edit targets `This event`, the Repeats pill
opens its list read-only and says why, as a tooltip and under the pills (`The repeat rule
applies to all events. Choose All events to change it.`). Like the repeat rule, the row is
disabled while a recurring edit
targets `This event`, since the policy belongs to the whole series, and says so after the
switches (`Guest permissions apply to all events. Choose All events to change them.`);
choosing `This event` returns it to the stored values. Save sends `guestPolicy` only when it
changed. Guests whose copies Macro holds follow at once, since the organizer's stored copy
hands its policy to theirs; others follow once Google syncs their copies. Turning `Invite others`
off replaces a guest's `Add guests` with `Only the organizer can invite guests.` (and, with
the forward flag on, `Forward invitation`). The update
refuses a policy change from anyone but the organizer with 403 `not_organizer`, and on an
Outlook event with
`provider_rejected`. `viewerCan.organize` marks the organizer of the displayed copy, including
on Outlook, where `setGuestPolicy` is false.
Google names the calendar an event was made on as its organizer, so an event on a secondary
calendar shows `Organizer` with that calendar's name, and its organizer email is the calendar's
id (`…@group.calendar.google.com`). Whoever can write that calendar organizes the event, as in
Google: details, guests, guest permissions and Delete work as on their primary calendar, on
every copy. A new event on a calendar other than the primary lists its creator as a guest only
when it has other guests, as Google's own client does, so an event of one's own shows as one
block in Google. With guests, Google also invites the creator's primary calendar; Macro shows
both copies as one event, sends the organizer's changes and Delete through the copy on the
secondary calendar, and keeps reminders and answers on the invitation. Google takes 15 to 30
seconds to carry the organizer's changes to that invitation; Macro shows them at once and never
falls back to the old title, description or guests meanwhile. To verify, create an event on a
secondary calendar with no guests and another with a guest, open each (no `Only the organizer
can change this event.`), change the title, add a guest, and watch the chip and details for 40
seconds (the new values must stay), then delete it, and check Google: the first shows once, and
both disappear from every calendar after the delete.
The details header's `Download .ics` icon button, beside `Copy event`, saves the event as an
iCalendar file named after its title, so it can be passed on or added to another calendar. The
file holds the series (its repeat rule, in the event's original time zone), title, description
as plain text, location and organizer, never the guest list or join link. A Macro call's
`Join Macro call` line and a location that is only its link are left out too, as event details
leave them out. Like `Copy event`, it
is absent from teammates' out-of-office chips. Its endpoint, document storage's
`GET /calendar-events/{event_id}/ics`, also exports an event shared with a channel the viewer
belongs to.
Beside it, `Forward by email` (shown under the same rule) passes the event on the way Gmail
forwards an invitation: it closes the details, fetches the same file, and opens a new email
from the open copy's inbox where `Email guests` does, with no recipients, the title as subject, a plain-text summary in
the body (title, when in the viewer's zone, the repeat rule in words, location, organizer and
description, never guests or a join link) and the `.ics` attached as a picked file would be.
Nothing is saved as a draft until you edit something. The file is `METHOD:PUBLISH`, so
recipients get a copy to add to their calendar, not an invitation they can answer; in Macro the
received email shows it as a shared event (see [Calendar invitations in
email](#calendar-invitations-in-email)). If the file
cannot be fetched, no composer opens and a `Failed to forward event` toast shows; to check it,
answer the `.ics` route with an error.
On desktop, every icon button in the details header (`Copy event`, `Download .ics`, `Forward
by email`, `Edit event`, `Delete event`, `Close event details`) and in the guests row shows its
name as a tooltip on hover, as does the close button of the recurring RSVP dialog. The desktop
recurring RSVP dialog opens with focus on its selected scope option (`This event` by default)
rather than its close button, so no tooltip covers the options and arrow keys plus Enter choose
and confirm a scope. Touch devices show no tooltips; the phone drawer's buttons keep the same
accessible names.

With the `enable-calendar-team-ooo` flag on, teammates' Google Calendar out-of-office
events overlay the grid as read-only chips titled `<name>: <event title>`.
`Team out of office` appears as a collapsed-by-default main row inside Calendars
when the team has other members. Expand it for up to five chosen member rows and
Configure for the full searchable people picker. The parent checkbox toggles chosen
overlays; disclosures and viewer/team member choices persist separately. With
chosen members, the group shows their next 90 days of absences, ten rows plus
More/Show less and date-navigation actions. No upcoming area appears for zero choices.
Coverage depends on each teammate connecting their calendar and
using Google's out-of-office event type.

Grid pages share fixed 91-day windows, each fetched once and refreshed by one
30-second poll while focused. Member visibility filters those cached windows
without another fetch. Routine sync notifications that explicitly exclude OOO
changes refresh in the background without returning to the skeleton. OOO changes,
sharing changes, and notifications without that guarantee clear cached rows and
close open OOO details immediately before refetching.
A failed ordinary refresh keeps each window's last loaded absences and selected
details visible until the existing 60-second privacy lease expires, while reporting
the error. Uncached windows and placeholder data never borrow absences from another
account or range; identity failures and explicit permission-change invalidation
still clear affected selections.

To mention an event, press `Copy event` in its details and paste, or type `@` and part of
its title, from the first character, in a composer that offers event mentions (message, comment and
document composers; spreadsheet and database cells and typed reference fields do not): where calendar search is on
(`enable-calendar-search-ui`), the menu lists matches under `Calendar events` (all of them in
one list on phones), one row per event with when it starts, and picking one inserts the same
chip a paste does, pinned to the found instance of a repeating event. Events someone shared
with a channel you belong to, and that are on none of your calendars, follow your own events
in that list without a marker, as documents shared that way sit beside your own; their chip
names the shared event, so it opens for whoever can already see it. Posting it elsewhere does
not share it on (only someone holding the event on their own calendar can), so people without
access see `No Access`, like any other mention they cannot open; clicking it (a tap on a phone,
which opens an opaque sheet) shows `You don't have access to this event`.
A calendar event mentioned in a channel message opens the calendar focused on the viewer's
own copy of the meeting. When a person holds the event on their own calendar and posts the
mention, it is shared read-only with the channel's current members: a member without a copy of
their own sees the mention's title and time, and its hover card adds a `Shared with you · not on
your calendar` line with no open action. Clicking such a mention shows that hover card
instead of opening the calendar; on a touch device, tapping it opens the same card as a bottom
sheet. That card also offers `Add to calendar` (behind the `enable-calendar-add-shared-event`
flag, on in dev only until a real Google import has passed there), which imports a snapshot of
the meeting onto the viewer's only writable Google calendar, or onto one they pick from a menu
when they have several. Microsoft cannot keep the meeting's iCalendar UID, so viewers
with an Outlook calendar and no writable Google calendar see `Adding shared events
requires a writable Google calendar.` beside the download. Google imports an event
only for its organizer or an attendee, so the
snapshot keeps the real organizer and lists the viewer, already accepted, as its only guest: the
meeting's other guests and join link stay out and nobody is notified. If Google refuses anyway,
the card says Google won't add the event to that calendar and points to `Download .ics`. The agent
adds the same snapshot with `AddSharedCalendarEvent` while the server switch
`ENABLE_CALENDAR_ADD_SHARED_EVENT` is on (off unless set): it uses the one calendar the card would
offer, asks which one when there are several, and meets the same refusals. The
mention then opens the snapshot, whose details say `Your copy of a shared event. It doesn't
update when the organizer changes it.` and offer no RSVP, `Add guests` or `Only the organizer can
invite guests.` line, since none of it would reach the meeting. It offers no `Edit event` on
desktop or in the phone drawer, and the grid does not move or resize it: its details are the
organizer's, and a composer that could change only its notifications would read as editing the
meeting. Its delete button is `Delete your copy`, whose dialog says the shared event stays as it
is. If the organizer later invites the viewer (for example by accepting their request to join),
Google's invitation lands on the same calendar event. Once Google's copy shows it (another guest,
which every Google meeting with guests has in its organizer, or a request for the viewer's
answer) the copy becomes an ordinary guest seat: the note goes away, and RSVP and `Edit event`
follow the organizer's guest permissions. A meeting that lists only the viewer, answered in
Google before Macro synced the invitation, still reads as a snapshot. If Google already holds the meeting on that calendar (an invitation Macro has
not synced yet), nothing is imported, a sync is scheduled and the card reports that it is
already on their calendar. `Download .ics` saves the event as an iCalendar file and is not
flagged. `Ask to join` asks the person who shared the event to add the viewer as a guest; it
shows only when that person's copy lets them add guests (they organize it, or it is a Google
copy whose organizer lets guests invite others and shows the guest list), and otherwise the card
reads `The person who shared this event can't add guests to it.` The card then shows
`Requested`, and `Invited` once accepted, and stops offering `Add to calendar` until the request
is declined: the sharer's answer is an invitation to the meeting, and a snapshot added meanwhile
would take that invitation in and stay a snapshot. The server refuses the copy in the same cases
(`join_request_open`, from the API, the SDK and the agent alike); a card that had not caught up
says `You've asked to join this event` and refreshes to `Requested` or `Invited`. The sharer gets a `calendar_event_join_request`
notification (Settings → Notifications → Calendar → Requests to join), which Home lists as
`<requester> asked to join <event>` with a person-plus glyph, like a comment row. It opens the event,
whose details list each request with `Add as guest` and `Decline` on desktop and in the phone
drawer. A new request appears in details already open, for the owner and delegates of the sharer's
inbox, without a reload; a repeated or refused ask changes nothing there. Adding writes the guest through the same invite path as `Add guests`, so Google or
Outlook sends the invitation and the mention then opens the viewer's own copy. Declining sends
the requester nothing, but their card then reads `Declined` and `The person who shared this event
declined your request to join.` with no `Ask to join`, and offers `Add to calendar` again. A
declined request stands: the server refuses another ask with 409 `request_declined`, so the
sharer is asked only once. An answer given anywhere else (a delegate, the API, another window)
drops the request from an open list and updates the requester's open card, without a reload. A
press on a row that had not caught up changes nothing and says so: `Already answered: <address> was
invited` or `Already answered: this request was declined`. The notification goes when the request is answered, by whoever answers
it and however they do, leaving the notifications of other requests on the event, when the
requester's account is deleted, and when the event goes (deleted in Macro, deleted or cancelled in
Google or Outlook, its calendar or inbox removed); deleting one occurrence of a series leaves it,
since the sharer can still add the guest.
A classic `@Macro` reply that
mentions an event does not share
it by posting the chip. It asks whether to share with the channel, and a yes in that thread
writes the same channel grant. Private and confidential events are never shared this way.
A calendar mention's chip says when the event starts after its title, in the interface
language and on the 12- or 24-hour clock chosen in Calendar settings: the time alone for an
event today (`Today` for an all-day one), the weekday for one within the next six days, and the
date (with the year outside this one) for anything further ahead or already past, so a meeting
next Monday never reads as this week's. Outside an editor on desktop, the keyboard reaches the
card too: focusing the chip opens it, `Tab` moves into its buttons, `Shift+Tab` from the first
returns to the chip, `Tab` past the last goes on to what follows the chip, and `Escape`, on the
chip or in the card, closes the card and leaves the keyboard on the chip, before the channel's
own `Escape` would return it to the message list. On the chip, `Tab` with the card closed,
`Shift+Tab` and the number keys never switch the channel's tabs. A card that closes another
way while the keyboard is in it (a scroll, the pointer leaving) leaves the keyboard on the
chip too, and a button that goes away under it (`Ask to join` turning into `Requested`)
hands it to the control now in its place. The label moves on with the day while the channel
stays open.
Every calendar mention's hover card shows the schedule, location, organizer and attendee
count, plus the first lines of the event description (its links open), and no last-updated
byline. A Macro call's generated `Join Macro call` line and a location that is only its link are
left out, as in event details, and a viewer holding the meeting gets one `Join Macro call` button
below the schedule, which closes the phone sheet as it joins. A read-only channel share gets no
join button, since a share never carries the join link. A mention of a meeting that was deleted or cancelled reads `Deleted`; clicking it (a tap
on a phone, which opens a sheet) shows `This event was deleted or cancelled.`, like a shared
event's card, instead of doing nothing. When the mention names someone else's copy of a meeting the viewer also holds (a shared
event they added or were invited to, or a meeting someone else mentioned), the card says how:
`Your copy is on your calendar` for a snapshot, `You're invited · on your calendar` when the
viewer's copy is a guest's, and `On your calendar` otherwise (the viewer organizes it, or it sits
in a delegated inbox), with an `Open` button that opens the viewer's copy. A mention of the
viewer's own copy shows neither. A shared-event sheet open on a phone stays up when the viewer
adds the event or is invited, and switches to that line and `Open` in place. Opening from the
sheet (`Open`, the title, or Open in New Split) closes it, since the native apps keep the
pane behind the opened one mounted. When Calendar opens on an event its loaded week doesn't
have yet, such as a copy added a moment ago while Calendar was closed, it syncs once and then
shows the event's details. The agent reads a mentioned event, including one only shared with
the viewer, with `ReadCalendarEvent`: the same fields, plus how the viewer holds it (their own,
invited, a snapshot, or only shared with them) and their join request.

## Scheduling — `/app/scheduling`

Booking management has a dedicated **More → Scheduling** workspace at
`/app/scheduling`. Its sidebar is titled **Scheduling** and separates
Booking links, Availability, Bookings, Insights, and Booking page without a
Calendar/Booking links switcher. The sidebar lists **Personal** first, then each team by
name as vertical, single-selection rows matching Email's inbox list. The active
row has a checkmark; the list scrolls when more teams are present. Selecting
a row switches the owner for the entire workspace; ownership badges appear only
in the top header, not on cards or tab content. Owner changes discard link/schedule drafts and stay disabled during saves.
Each tab's heading appears in the main topbar, with its description available
through an info tooltip rather than a separate large header. Desktop Booking links
uses one header row: title and owner, a grouped **Create with agent** icon,
outlined **New**, and expandable Search. Command-F expands and focuses the
search field; Escape leaves it with the query kept (an empty field returns to
the icon), and Close clears it and returns to the icon. New opens the
manual editor. On touch devices, the header has separate
sparkle and plus buttons for agent and manual creation. Create with agent opens an editable,
unsent request in an agent conversation and carries the selected Personal/team
owner privately. The agent reads current settings and asks for approval before
saving; opening the conversation does not create a link. If a booking-page draft
is still unsaved, resolve its Save/Discard prompt first. Keep editing cancels
the launch without creating an agent session. Successful create/edit
tool results refresh the matching profile when its cached revision is older.
Read-only owners do
not offer creation actions. Link rows use the full pane width with the same rounded
list-hover treatment as Drive and Email: acceptance switch, link icon, name,
description, then larger task-style URL-path, duration, and scheduling-type pills
with matching surfaces. Scheduling type reflects the saved link mode: Individual,
Collective, or Round robin, with a corresponding icon. Pills wrap on narrow panes
and align with the title on touch devices. Row content has no hover tooltips.
The Booking links list, empty or not, starts with the Scheduling `TutorialRow` (from `features/video-tutorials`) once that video is in its catalog.
Paused links appear dimmed but remain editable. The URL pill offers Copy link and
Open in new tab. Desktop More and right-click menus share Copy link, Preview,
Edit, Duplicate, and Delete. Touch rows hide More; hold a row to open the shared
mobile action-drawer style, headed by the link title and a circular close button.
The action list scrolls independently while its heading remains visible.
Focus the title and press Shift+F10 or the Menu key for keyboard access to the same
actions. Escape restores title focus; choosing Edit or Duplicate closes the
action surface before opening the editor. Editing actions remain available to every team member.
Open the URL-pill dropdown with a pointer. Enter/Space opening currently loops in
nested scroll containers; avoid keyboard opening for that dropdown.
Clicking a link's name or description opens **Booking link details**, a summary-only
dialog that reuses the create/edit Review contents. Title and Description are
stacked labeled values, followed by a Link field with the copy action beside its
URL. Active links offer Copy; the footer contains only Edit for authorized owners.
On touch devices, details use a content-sized drawer capped at 80% of the viewport.
Only the summary scrolls; the heading, circular close control, and Edit footer
stay visible. Opening Edit first dismisses the details drawer.
Close details with the header close button, Escape, or outside dismissal.
Paused links still show their details. Legacy links requiring confirmation show
Paused without Copy because they cannot accept bookings. Read-only viewers can view details
without an Edit action or status toggle. Team members can choose **Edit
booking link** in the dialog footer or Edit in either row menu. Closing details
restores focus to the row; editing opens the unchanged five-step flow, including
Review. Viewing details does not save changes or fetch another copy of the profile.
Narrow panes wrap properties below the link text.
An open Bookings list reads its bookings again whenever the host's calendar
refreshes (`refresh_calendar` `synced`, which a guest's booking, move or cancel
sends, since each writes the host's event) and when the connection websocket
reconnects. While a booking is still `processing` it reads them every 2 seconds
for half a minute, then once a minute: the calendar hears of the change before
the booking's status is saved. A failed refresh keeps the bookings on screen
without an error; the error shows only when there are none to show.
Booking date filters remain below the topbar. Tab content aligns with the left
content gutter instead of using automatic horizontal margins. The selected tab and
owner survive reload through route search state (`tab` and `owner` in the
`scheduling` namespace). Desktop tab and owner navigation stays in the sidebar.
On touch devices, Scheduling uses the same horizontally scrollable pill strip as
Drive. The leading island contains the Personal/team owner selector and the New
plus button when permitted, followed by the separate Booking links, Availability,
Bookings, Insights, and Booking page pills. Booking links also retains its
Create with agent action in the leading island. The owner drawer restores focus
to its trigger after selection, Escape, or outside dismissal. Long owner names
truncate while the control's accessible label retains the full name.
The main Scheduling view has no header Back button. During schedule editing,
a separate **Back to availability** pill sits beside the editor-title pill, while
owner and creation controls hide. Back or the editor footer's Cancel returns without saving.
The content and editor footer clear the floating
header and bottom dock. Calendar's booking actions open this workspace.
Date fields in Availability, Bookings filters, custom Insights ranges, and rescheduling
open a shared mini-calendar instead of the browser's native picker. Use the month
heading or arrows to navigate, then select a day; arrow keys move the focused day.
**Today** selects the current local date. Optional fields also offer **Clear**.
Date limits disable out-of-range days. Escape closes only the mini-calendar and
returns focus to the date field, preserving the surrounding draft.
**Booking page** is a full-width, height-filling public-page canvas, with no
centered workspace width cap or separate details panel. **Edit** and **Preview**
mode tabs float at the top-left of the canvas; the accent **Save** action floats
at the top-right in Edit mode only. **Revert** appears beside Save when the name or
introduction differs from the saved page, and restores both saved values. Both
controls are disabled while saving. The controls overlay the canvas without a
separate header bar, divider, or reserved header height.
Edit mode places outlined Display name and Introduction inputs where guests see
the heading and description.
A page never named (blank, or the old default `My calendar`) opens with the
owner's name, or the team's on a team page, and guests see the same; clearing
Display name and saving brings it back. An owner with no name shows no heading.
The outlines sit four pixels outside the text boxes, adding visual padding without
changing text positions or moving the meeting cards. Introduction grows with its
text and uses the preview's typography. Preview mode removes the inputs, outlines,
and Save/Revert actions, showing the draft with the real public-page layout.
Switching modes keeps edits; return to Edit to save. Switching workspace tabs or
owners with edits opens **Save booking page changes?**: **Save** persists before
continuing, **Discard** restores saved values, and **Keep editing** cancels the
navigation. A failed save keeps the draft and displays the error for retry. The
split-router leave guard protects navigation away and closing the split. Browser
refresh/close uses the browser's native unsaved-changes warning. Browser Back and
Forward also show the same prompt when they change the Scheduling tab or owner.
The canvas scrolls
behind the floating controls. Its branding, published meeting cards, and empty
state reuse the public page's components. Meeting cards are
display-only, so editing cannot start a real booking. Above the canvas, **Copy
link** copies the saved page URL without displaying it or opening the guest page.
After copying, the icon briefly fades to a green check without shifting the
button, then returns. Failed copies keep the copy icon and report the error.
Feedback respects reduced motion. Sharing remains disabled until the page is saved.
There is no extra owner badge above the canvas,
but the workspace topbar still identifies Personal or the selected team.
Fields stay disabled while saving or for read-only viewers. Every team member
can edit a team's page. Drafts remain separate for each owner, saving
updates only the selected owner, and failed saves retain edits for retry. There
is no separate Booking settings shortcut or Settings → Booking links page.
Public booking URLs remain unchanged. Calendar connections and integration
shortcuts continue to open Settings → Calendar.
On desktop, Bookings puts its title, filter island, status tabs, and expandable Search in one top row. Booking-page Edit/Preview tabs and Save/Revert actions use the same rounded control surfaces. Touch layouts retain their existing controls.
In Availability, the topbar reads **Availability** and shows the selected owner.
The same desktop header row contains **New** (**New schedule**) and an expandable
**Search schedules** icon (name or time zone); on touch devices, New moves into
the header island and search keeps its existing full field.
Schedule cards show the default badge, time zone, a Monday-first
week preview, grouped hours, and booking-link/date-exception counts. **Preview**
uses an eye icon and opens all weekly hours and date exceptions without editing,
including for read-only users. Empty weekly hours say **Not set**; empty date
exceptions say **Unavailable**. Unsaved time-off annotations appear in the draft
only. The actions menu offers **Set as default**, **Copy schedule**, and
**Delete**. On touch devices, hold a schedule card to open these actions in a
drawer; the desktop More button is hidden. Shift+F10 or the Menu key on the
schedule name opens the same actions. The drawer uses the schedule name as its
heading, with a circular close button and an independently scrolling action list.
Closing restores focus to the card; Copy schedule and Delete wait for the drawer
to close before opening the editor or confirmation.
Delete opens the shared confirmation dialog; schedules used by booking
links instead explain that those links must move first. Cancelling restores focus
without changing the schedule. While a delete is saving, focus returns to the
schedule list rather than a disabled action. Returning from a copied-schedule
editor restores focus to the card's name on touch or its desktop action button.
Long names/hours have tooltips and remain contained at narrow widths.

**New schedule** opens **Create schedule**; the title or **Edit schedule** opens
**Edit schedule**. Both hide the list toolbar and show the editor title with
**Back to availability**. The editor follows the stored schedule model rather than
treating the calendar as a drawing surface: **Schedule details**,
**Weekly hours**, and **Date exceptions** remain visible. Weekly rules open inline;
date exceptions open in a shared dialog over the calendar. The large transparent
schedule title is directly editable. The aligned time-zone field and browser-local
**12h / 24h** display preference sit beneath it. Changing the time format does not
change stored hours.

**Weekly hours** lists all seven weekdays with their available hours, explicit time
off, or **Not set**. Each row's Add/Edit action opens that weekday's complete hours
inline. **Add hours** starts at the last row's end and extends one hour; the first
range starts at 09:00. The inline hours list has its own bounded scroll area;
Add hours and Apply/Cancel remain outside it. Adding scrolls only the list to the
new range. Each range has an **Available / Unavailable** choice, exact
start/end times, **All day**, and removal. All day sits beside the time inputs when
space allows. It disables the inputs and displays the saved **00:00–23:59** bounds;
turning it off restores the previously entered times. Add hours scrolls the new
range into view. It is disabled while any range is all-day, while the last range
is invalid, or when a full hour cannot fit before midnight. For breaks, turn off
All day and use separate time ranges. **Apply weekly hours** replaces that
weekday's two interval sets without changing other weekdays or date exceptions.
Removing a range moves focus to a surviving range or Add hours, not
another Remove action.

The **Calendar preview** stays on the right at wide sizes; narrow layouts stack it
below weekly hours. It has square date cells, month navigation, and a current-date
highlight without a Today label. Available hours use accent bars and draft time
off uses gray bars. Only available windows persist; all other times are non-bookable.
The weekday headings open weekly hours. Clicking a date or any of its bars opens that date's
complete hours in the date-exception dialog without expanding the calendar layout.
Dragging across dates selects an inclusive range. Keyboard users focus a date and
press Enter or Space; focus moves into the dialog and returns on Apply, Cancel, or
Escape. Escape closes a nested date picker before the exception dialog. Dragging
at the viewport edge scrolls the calendar or its surrounding content. Release,
Escape, and pointer cancellation stop scrolling.

**Add exception** opens the same dialog with a shared date picker.
Changing its date while unchanged loads that date's existing effective hours. A
multi-date selection shows natural-language dates instead of a date picker. Shared
hours prefill the range list; different hours never copy the first date's values or
invent defaults. Only the range list scrolls; the dialog heading, date controls,
**Add hours**, and action footer stay fixed. The footer uses larger action buttons:
**Clear selected hours** on the left and **Cancel** / **Apply** on the right
(wrapping on narrow screens). Add hours explicitly sets
a replacement for every selected date, or choose an individual date with
**Dates to edit**. **Apply exception** / **Apply to N dates** replaces the complete
day's draft hours atomically. Invalid times, overnight ranges, overlapping
available/time-off ranges, and excessive intervals
or dates are rejected before changing the draft schedule.

Date exceptions replace weekly hours, rather than adding to them. **Clear selected
hours** creates an empty exception: that date remains non-bookable and does not
inherit weekly hours. Exception rows spell out the date and saved available hours.
Their Remove action removes the entire exception and restores weekly inheritance.
Saving sends only available windows using the existing backend contract. Time-off
annotations are local to the draft and disappear after saving/reloading; unset and
explicit time off are not stored as separate states. Timed exceptions show only
their stored available hours in the editor; empty exceptions show all-day unavailability.
There is no separate stamp mode or single-range conflict-replacement flow; edit
whole-day rules directly instead.

Changed editor fields protect the draft from date selection, month navigation,
and switching weekday rows until Apply or Cancel. An unchanged exception dialog
can dismiss on an outside click; changed exception drafts require Apply, Cancel,
or Escape. Reverting to the original values unlocks navigation. Opening an editor
alone does not change the schedule. Apply updates the local schedule draft, never
the server. Finish or cancel the editor before **Save schedule**, which is the only
persistence action. **Clear schedule** beside the title clears all weekly hours,
date exceptions, and pending editor work while preserving the name and time zone.
**Back to availability** or the footer's **Cancel** discards the entire draft. All action buttons use shared Button.
Schedule-card **Copy schedule** still opens a new draft without changing the
original. Leave the editor to discard verification drafts instead of modifying
hosted data.
The selected Personal or Team owner appears in the workspace header, not on link or schedule cards.
Search booking links by title, description, or slug within the selected owner.
Every team member can edit team links, schedules, and the booking page. The standard
**New booking link** action opens a dialog without saving anything, including when no
schedule exists. It grows to 42rem wide and retains an 8px gutter on narrow screens.
Editing steps stay at 36rem when space permits. Review can grow with its content.
Both are capped for the viewport, safe areas, and virtual keyboard. The header and
footer stay fixed; content scrolls when it reaches the height limit.
Header, content, and footer use matching 24px horizontal padding on wider screens.
The fixed header has no bottom divider. The active step heading sits on the left,
with a compact continuous progress bar on the right. Its accent fill extends
through the current step. The current step number sits before the heading and
matches its typography and color, without a visible button frame. Click it to open
a dropdown listing all five steps, with the current step checked.
Earlier steps open directly; forward jumps validate all earlier steps and focus
the first invalid field if needed. The step menu supports keyboard navigation
and locks while saving. Footer and section dividers use contrast-aware border tokens
in light and dark themes. Field and section subheadings use smaller,
normal-weight, muted text, while entered values retain their normal contrast.
The footer keeps Cancel at the far left; Back sits beside Next and is absent on
the first step. Step content has no separate tabs. Inputs use consistent styling
and rounded pill presets whose selected accent or unselected muted text stays
unchanged on hover.
The screen-reader-only title identifies New personal booking link, New team booking
link, or Edit booking link. It has five steps:
Details, Location & availability, Questions, Booking rules, and Review.
Details contains title, description, and duration.
If the server rejects a field on save, the editor keeps the draft and returns to
that step. A calendar refusal shows the message beside **Calendar account** even
when the only choice is the primary inbox. Unrecognized errors stay beside Save.
If automatic setup finds that the last calendar was disconnected, the personal
page shows the reason beside **Connect calendar**.
Next validates required values without saving; Back preserves the draft and
control state and returns to the preceding step even if external schedule changes
invalidate earlier values. Next and Back move between steps and focus the active
content. Step content uses compact top padding below the header.
Review sections have no dividers and share a fixed left icon column. Headings and
all section content align in an indented content column. Title and Description
are stacked label/value fields, followed by the Link URL and its copy-link icon.
There are no Review Edit actions; use Back to change values. Icons appear beside
section headings, not individual values. Values sit closely below their plain
labels. For saved links, the Link field shows and copies the persisted booking URL
without saving pending edits. New and duplicated links show their draft URL and
have no copy action until saved. Meeting buffers combines nonzero before/after values and shows
No buffers when both are zero.
On Review, the warning-triangle action sits closely beside Questions and opens a bounded help popover
explaining that name and email are always collected. The note stays hidden until opened.
Existing links show an Enabled section with a power icon after Booking rules.
Only the switch appears below the heading; its accessible label is Enabled.
Pausing or reactivating changes only the draft until Save changes. The control disables while
saving. New links retain their active default; duplicates retain their paused default.
Use automatic confirmation updates a legacy link's draft without saving or leaving
Review. Reset team settings restores the default hosts and scheduling type in the
draft and stays on Location & availability.
The footer primary action is Next until Review, then Create link (Save changes
for existing links), with a plus icon for Create link. Save draft is not available.
Cancel, Escape, and clicking outside request closing. If saved values differ from
the initial draft, a Discard changes? confirmation offers Keep editing or Discard
changes. Keeping the draft restores focus. Discard waits for confirmation teardown
before closing the editor and returning focus to its booking-list opener, without
saving. Unchanged or reverted drafts, step navigation, and empty question
placeholders do not prompt.
Validation errors return to the relevant step, outline affected controls, and appear
immediately beneath those controls. Correcting a field clears its error without
another Next click.
Submitting with Enter or Next focuses the first invalid control and scrolls its
message into view. Live edits clear errors without moving focus to another control.
Save failures appear beneath the action that attempted the write, not in a banner.
The progress indicator exposes Step X of 5 and the active heading to assistive
technology. It updates on each step. Stepper animates the body
while retaining controls. Back and Next remain text-only. Saving disables
navigation and editor actions.
Description sits below the title/link area. Neither description nor duration has
an info icon. Duration always shows a slider with numeric hours/minutes fields
sharing a compact frame on the right. Both parts stay visible, including `0 hours`
and `0 mins`; the unit labels are fixed, with no selector, presets, or minus/plus
buttons. Excess minutes normalize into hours on blur. Errors appear below the
slider and say “Duration must be between 5m and 8h.” Min/max labels appear
above both ends. The slider uses 15-minute adjustments with a 5-minute lower limit;
Ctrl enables one-minute pointer or keyboard adjustments. The shared Tooltip component
shows each slider's current value on hover, focus, and drag, anchored to its thumb.
Duration tooltips show hours and minutes in the shortest units (`30m`, `1h 15m`);
screen readers hear them spelled out.
Pressing a thumb without moving it preserves exact values, including values beyond
the displayed scale. Duration dragging reaches the full 480-minute maximum.
Saved exact values stay unchanged until an explicit input or slider movement.
The pencil icon beside the URL opens an optional custom-link popover. A blank
custom link uses a unique automatic URL based on the meeting title. New title-based
links receive a suffix when another link already uses that URL. Renaming a saved
link preserves its URL; only explicit custom-link edits or Reset to title change it.
Only entered custom links validate their format; Reset to title generates a unique
URL for the current title.
Escape closes the popover without closing the editor and returns focus to the pencil
icon.
Location offers Macro call, Google Meet, and Custom presets. New links default
to Macro call; booking creates a call and adds its join link to the invitation.
The selected option uses a subtle accent tint, accent text, and an accent border.
Custom shows an address or URL input; either video option shows joining
instructions. Switching presets preserves the entered location/instructions. Availability keeps its
schedule picker without an extra Availability schedule heading. The selected schedule's
weekly hours and timezone appear directly beneath the picker. This summary does not show
live calendar free/busy or date overrides. First-time links use the default draft schedule
until saved. Calendar busy-time exclusions appear in the help popover beside
Availability. A personal link whose owner has more than one connected account
shows a Calendar account select below Availability, listing each inbox whose
primary calendar they can write by its address (the primary first). Bookings
land on that account's calendar and their invitations come from its address;
choosing the primary account stores none, so the link follows the primary
inbox ("Primary account" when that inbox lists no calendar to book on). In the
editor, a link whose account is no longer connected shows "Disconnected account"
and asks for another before that link is saved, as it does for former team
hosts; saving the profile's other links is not blocked. Google Meet on an
account that cannot add video meetings (an Outlook inbox without Teams) blocks
saving too.
A chosen account that needs reconnecting shows a note that the link offers no
times until it is reconnected. Review and the link's details list the account.
Team links group Scheduling type and Team hosts under Team scheduling
in Location & availability. Collective and Round robin use pill selectors above
Team hosts. The header's icon-only Reset team
settings action restores the default mode and hosts, and is disabled at those defaults.
A warning icon to the right of Team hosts opens the connected-calendar requirement.
Collective requires all selected hosts; Round robin assigns one available host.
Team hosts uses a compact searchable, virtualized multi-select that opens downward
outside the dialog so its bounds do not clip the options, with avatars and selected
checkboxes. Selected hosts appear first when the dropdown opens; toggling hosts
keeps the current row order. Search matches names and emails; selections stay in
the draft until saved. Escape closes only the host dropdown and restores its
trigger focus.
Selected former members remain visible for removal, and validation requires at
least one current host. Personal links remain Individual and omit team controls.
New links show two optional question fields immediately; existing questions keep
their values and Required options. Blank or whitespace-only rows never block
navigation and are omitted from Review and saved configuration. The name/email
explanation appears with a warning triangle above the fixed footer on Questions;
Review puts it in its help
popover. Each question has no inset card or padding, and shows Required and an
icon-only Remove control beside its label, above the input. There is no bulk
Remove questions action. Removing an
individual question focuses the next question, the previous question after removing
the last one, or Add a question if none remain. Booking rules has no outer
disclosure or Remove action.
Booking rules shows a Booking range heading and click-open info popover above one
two-handle slider. The short popover explains how soon a meeting can start after
booking and how many days ahead guests can book. Exact
current-value inputs replace the static scale endpoints above the track: earliest
on the left and latest on the right, including on narrow screens. There are no
visible question labels, unit menus, or section divider lines. Both offsets are
measured from now, not from one another. These rules restrict meeting start times,
not when the link is active. The scale gives hours and days more room, with visible
landmarks at 1 hour, 4 hours, 1 day, 7 days, and 14 days, ending at 30 days.
Values above thirty days remain at the right edge without changing their exact
stored value; the latest input accepts up to 365 days. At that edge, increase keys
and End preserve the exact value; a decrease key moves back below the displayed
limit. Moving one handle changes only that endpoint. Earliest gestures use
15-minute steps below 2 hours,
30-minute steps below 4 hours, hourly steps below 1 day, and daily steps beyond.
Ctrl enables minute-level pointer/arrow adjustments, including stationary clicks;
latest arrows step in days. Earliest PageDown at one day returns to 23 hours.
Horizontal arrows follow the reading direction. Slider
gestures keep the endpoints ordered; exact inputs preserve equal/reversed values
and show existing cross-field validation instead of silently changing the other end.
Earliest supports 0–10,080 minutes; latest supports 1–365 days. Latest must extend
beyond earliest. Invalid ranges block Next/save and focus the affected input.
Time-slot interval uses preset pills for 5, 10, 15, 20, 30, 45, and 60 mins,
plus Custom. Custom reveals a compact exact input supporting 5–480 minutes.
Daily booking limit uses No limit, 1, 3, 5, 10, and 20 preset pills, plus Custom.
Its exact input supports 0–100 bookings; zero saves as null. Both pill rows wrap
on narrow screens. Selecting Custom focuses its input without changing the value.
Typing a preset value manually keeps Custom selected. Selecting a preset hides the
exact input. The frequency controls have no sliders.
Time between meetings appears last, with separate before/after number inputs and no
sliders. Booking range, time-slot interval, daily booking limit, and Time between
meetings have 32px vertical gaps between sections.
Other sliders display min/max labels above their ends; Booking range displays
editable current values instead.
Enter in any exact input never advances the step or saves the link. Validation,
field bounds, unit conversion, draft retention, save, and discard behavior remain
unchanged. Errors stay below controls; stored fractions stay visible until corrected.
Booking range displays earliest as whole hours and minutes, such as `1 h 30 m`;
its thumb tooltip uses the same format. The earliest textbox accepts `1 h 30 m`,
`1h 30m`, or `90 m`; a bare number means minutes. Partial text stays local until
it parses, and blur restores the last valid draft in hours/minutes format. The
latest input and tooltip use days only, never weeks. Neither endpoint has a unit
menu. Other number/unit controls use NumberUnitInput on Kobalte NumberField and
retain their unit menus. Exact input frames stay visible above, beside, or below
sliders; no slider/input control shows minus/plus buttons. Duration fields accept
whole hours and minutes, preserve exact minute values, and normalize on blur.
Other controls keep booking counts and minute/day units whole.
Parsed out-of-range duration and notice values remain visible in the draft;
validation blocks Next/save with an error until corrected. Blank or non-parsable
time text stays local; blur restores the last parsed draft value. Other number/unit
inputs restore their last valid values after blank or out-of-range input.
Explicit unit choices replace the previous preference. Saved values remain whole
minutes or days. Slider movement never overwrites another endpoint or a clipped
exact value. No limit and zero save as null, preserving the backend contract.
Questions are booking-specific text answers with labels and Required checkboxes,
not forms. Only Create link or Save changes persists the draft.
Configured options remain visible when editing. **Create link** uses shared primary
action styling and activates a fresh link. Closing an edited link requests discard
confirmation. The first link and any default
working-hours schedule are saved together. Existing links can still be edited,
toggled, duplicated, deleted, previewed, and copied. Editing an inactive link does
not activate it. Duplicated links stay paused on Create link; only fresh New
booking link drafts activate by default.
Booking-link card options use the shared Dropdown menu with padded Groups and
standard icon/text items; Delete sits in its own separated group. Immediate activation
switches use the shared accent-colored ToggleSwitch without custom color overrides.
Changing workspace sections or owners, including browser history, dismisses and
clears unsaved link/availability editors instead of reopening stale drafts. UI
navigation stays disabled during saving; hidden owners cannot retain open dialogs.
`Availability` manages named weekly schedules and date overrides in an IANA time
zone. Set a default schedule for new booking links; a schedule cannot be deleted
until its booking links use another one. Collective and round-robin team meetings
respect each host’s personal default hours when configured, plus busy calendars.
Team membership remains in team settings. Team-host selection and collective
or round-robin assignment live in the link dialog. Booking-page identity is
configured in the Scheduling workspace's Booking page tab. `Bookings` uses the
shared view search bar and redesigned meeting cards grouped by date in the selected
display time zone. Cards span the pane. Their left column stacks status above
weekday, date, and year. The right-hand details group includes a clock icon with
the time range, a timer icon with duration, and host/location metadata. Metadata
items wrap as whole groups before their text wraps; long values wrap only when
wider than the available row.
Time ranges keep each clock value intact and wrap only between endpoints on narrow
cards. A shared timezone stays beside the range when space allows; overnight bookings
show an explicit end date, and daylight-saving changes retain both timezone labels. Borderless
status tabs show Upcoming, Unconfirmed, Past, Cancelled, and Needs attention when
calendar synchronization needs help. The filter button immediately right of
search groups the booking-link filter, display-timezone selector, and date range.
Touch uses the shared circular filter button and mobile filter drawer, with
collapsible **Booking links**, **Time zone**, and **Date range** sections. Options
are selectable rows, longer lists include search, and dates edit inline. The
close button restores focus; Clear all resets the selected booking-link filter.
Desktop uses a popover. Status tabs remain outside the filter surface.
The main card column gives the larger title a text-align-left
icon, followed by the guest name with a person icon and an icon-free email aligned
under the name. The name and email have a compact 4px gap; other detail groups use
consistent 16px gaps, independent of the date column's height. Card status uses
a colored dot and label without a pill outline or padding;
details keep the property-style badge. More sits immediately to the left of
Join meeting or Confirm on desktop, aligned with the metadata row on wide cards.
Actions retain their full size; narrow cards place them below the metadata.
On touch devices, More is hidden; hold a booking card to open its action drawer.
Shift+F10 or the Menu key on the card also opens the actions. The drawer uses the
booking title as its heading and has a circular close button above its scrolling
action list. Closing restores card focus; Details, Reschedule, and Cancel/Decline
first dismiss the drawer before opening their destination.
Cancelled cards are dimmed. Click a
card's main content to open Booking details, including host names,
location, the guest's time zone, and question responses. Status sits beside the meeting
title. Permitted footer actions stay grouped in Cancel/Decline, Reschedule, and
Join meeting (or Confirm for a request) order. Cancel and Decline use destructive styling.
More and right-click menus provide the same permitted actions as the details dialog.
Team owners/admins can confirm requests and manage any booking. Assigned hosts can
reschedule or cancel their own future confirmed bookings without admin access. Cancellation asks for confirmation before releasing the
reserved time. The confirmation appears above the details; Cancel/Decline scrolls it
into view and focuses Keep booking. Keep booking returns focus to Cancel/Decline. After a confirmed meeting ends, an assigned host or team admin can
record attendance or a host/guest no-show in its details.
Open **Filters**, then the date-range control to choose From/Through dates and
Apply dates (initially 30 days before and after today). On touch, Cancel discards
the date draft and closes the filter drawer. Closing without applying keeps the
loaded range. Escape closes an open date picker first, then the filter drawer,
including when a closed date field has focus.
Loading dates use your browser time zone; changing the display
time zone only changes card grouping and displayed times. Shorten the range if more
than 5,000 bookings match.
Pending requests from older configurations appear under Unconfirmed. New approval-only links are disabled;
new links use automatic confirmation and provider calendar invitations. Existing approval
links must switch to automatic confirmation before accepting new bookings.

`Insights` reports the selected personal/team owner with 7/30/90-day or custom
ranges, booking link/host filters, previous-period comparisons, event trends, meeting
hours, no-shows, popular booking links, and host counts. Download exports the filtered
bookings to CSV. Metrics use booking start dates in the default schedule’s time
zone; failed/processing requests are excluded. Completed means ended confirmed
bookings excluding recorded no-shows. Rescheduled counts bookings with recorded
reschedule history. Ratings/CSAT are not shown because no survey data is collected.
Oversized result sets return an error instead of silently truncating insights.
The top toolbar places the filter button beside **Download**. Touch uses the
shared circular filter button and mobile filter drawer, with collapsible
**Booking links**, **Hosts**, and **Date range** sections. Selectable rows replace
nested dropdowns, and the date section includes presets and inline custom dates.
Desktop uses a popover with booking link, host, and date-range selectors.
Clear all resets booking link and host filters. Closing and reopening keeps selected
filters; nested menus and date pickers dismiss before the filter surface.
Closing the drawer restores its trigger.
The desktop host filter uses Tasks' Assignee submenu search header, compact rows, and small
avatars, but selects one host at a time. The selected host has a trailing checkmark,
not a leading checkbox, and stays pinned first on reopening. Its searchable,
virtualized list is capped at 240px tall. Rows show names without email subtitles;
search still matches names and emails. Screen readers announce emails to distinguish
names.
Choices include the signed-in user, team members, booking-link
hosts, and hosts from loaded bookings, without duplicate IDs or a display limit.
Historical hosts absent from the member directory remain available as Former member.
A selected historical host stays selected and visible after date-range changes,
even when the new range has no bookings for that host. Select All hosts to remove
the host filter. On desktop, Custom range opens a submenu with Start date and
End date fields, with Clear on the left and Apply dates on the right. Touch shows
these fields directly in the Date range section. Draft changes do not alter the
report until applied. Clear empties both date fields
and removes validation errors without changing the report; Escape discards drafts.
The Events card includes an outcome donut with one slice per booking outcome:
Completed, Upcoming, Cancelled, Pending approval, Host no-show, or Guest no-show.
Rescheduled remains a separate metric because a rescheduled booking also has an
outcome. The outcome rows show counts by default. Use the # / % buttons above the
rows to switch between counts and percentages. Focus or hover a slice to read
both values. The donut total remains a booking count. Event trends and
Popular booking times use lazily loaded Observable Plot; the donut uses D3.
Popular booking links and Bookings by host use simple name/count rows with progress
bars relative to the highest count. Toggle trend series in the legend, or focus
the trend chart and use left/right arrows to read dates. Each Plot chart also
offers a data table. Performance retains separate time and no-show metrics rather
than putting different units on one scale.
Insights fills the available content width. Wide panes stack Popular booking links,
Popular booking times, and Bookings by host in a column beside the metrics and
event trend. Narrow panes move the same stack below the metrics and event trend.
Layout responds to the pane width, including split views, rather than only the window width.
Scroll the report to reach every metric, chart, and table; the report owns its
vertical scrolling without clipping the lower sections.

## Calendar invitations in email

In `/app/component/mail`, open an invitation message; the same card appears in
`/app/email/:threadId`. Saved details appear below the sender without waiting for calendar
sync. Expand guests and descriptions with their explicit controls. `View original email`
is an accessible disclosure that starts closed and stays open across unchanged
permission refreshes and window refocus on desktop and mobile; attachments remain below it.
ICS attachments show a calendar icon in the attachment pill and file headers on
desktop and mobile, including when the email uses `application/ics` or a
parameterized `text/calendar` MIME type. The pill's download button saves the
file without opening it and without adding it to Drive. Opening the attachment of a message that shows a
card opens a dialog (a drawer on phones) with the same card, so its RSVP or `Add to calendar`
works there, and `Download .ics`, which saves the file the same way. When an
invitation's card falls back to the saved invitation (the event matches nothing on your
calendars), its status line reads `Saved invitation.` in the dialog; the card in the email
adds that the original email or invitation attachment has more options. A shared event shown
without a calendar check reads `Shared event.` in the dialog the same way, while the card in
the email points at the original email or event attachment. The card stays put while the
thread refreshes. Close, Escape, or dismissing the phone drawer returns focus to the
attachment chip; `Open in calendar` closes the dialog before the calendar opens, including
when Calendar is already open in another split, without pulling focus back to the email. A
calendar file with
no card (nothing Macro could read) downloads directly, and an Outlook cloud-reference `.ics`
opens its Outlook page like any other reference attachment.
Related recurring components are grouped behind their own disclosure. Only mail synced
after the feature shipped gets a card; older invitations render as plain email.
A newly arrived scheduling update shows RSVP and Join only once its calendar state has
been checked. A series invitation shows its current or next live occurrence.

Descriptions render sanitized rich text, including emphasis, links, and lists.
Plain-text line breaks and literal angle brackets (such as `<bob@example.com>`)
remain readable. Use `Show more` / `Show less` to expand or collapse the description;
description links use the host's normal link-opening behavior. Long unbroken text
(Google's Meet separator, long links, forwarded mail) wraps inside the card in a narrow
pane, and the guest names stay level with their icon beside `+N more`, which
keeps a 44px tap target on touch.

A published event file (`METHOD:PUBLISH`, what `Forward by email` and, for a Google
organizer, `Forward invitation` attach) is a shared
event, not an invitation: the card reads `Shared event organized by <organizer>` and never
shows Yes / Maybe / No, a last response, or a waiting-for-sync line. When the viewer already
holds the meeting it says `On your calendar.` with `Open in calendar` and `View your day`;
when the meeting is on more than one of the viewer's accounts it says
`This event matches multiple accounts. Open your calendar to choose.`, as an invitation does.
During the first sync of a connected inbox with no discovered calendar, a viewer with
no writable calendar sees `Syncing your calendar…` where the add action will appear.
The event composer hides its empty picker and shows the same notice in place of Create event.
The viewer can edit the draft while the sync runs. Once a writable calendar arrives,
the picker and Create event return in the same composer with the draft intact.
The calendar delta refreshes the list after discovery with its own GraphQL
operation, so an in-flight cache read cannot intercept the network refresh.
When the calendar check confirms the viewer does not hold it, the card says
`Not on your calendar.` and, behind the `enable-calendar-add-shared-event` flag, offers
`Add to calendar`, which imports the same snapshot as the channel-share card
(the viewer's only writable Google calendar, or one picked from a menu; the real organizer
kept, the viewer as the only guest, nobody notified), except that it keeps the join link the
file carries, through email service's
`POST /email/threads/{thread_id}/messages/{message_id}/calendar-invitations/{invitation_id}/copy`.
The server reads the event from the saved email, never from the request. The card then
resolves to the snapshot. A single occurrence, a cancelled event, a time that cannot be read,
and mail saved before recurrence was recorded on the snapshot get no `Add to calendar`.
An Outlook calendar without an eligible Google destination shows `Adding shared events
requires a writable Google calendar.` with the shared event details.
A card whose check is pending says `Checking your connected calendar…`. A reader without
a calendar sees `Connect a calendar to add this event.` A failed check shows `Calendar
unavailable. Saved event details are shown.` A failed refresh after an earlier `Not on your
calendar.` keeps that line under the unavailable notice and withholds the button.

A connected, resolved invitation shows the responding address and Yes / Maybe / No.
Calendars connected through a linked inbox also resolve here, sharing `viewerCan.rsvp`
with calendar event details and answering with that inbox's address. Access is one-way
(main account to the delegated inbox); another inbox owned by the same child account
stays private, and removing the link removes invitation and response access.
Local verification requires both email and calendar services: email supplies saved
snapshots and resolves them against the synced calendar, while calendar service handles
the RSVP write. With calendar service's `CALENDAR_SYNC_ENABLED` off, its RSVP route is
not mounted, so a response fails with an error. Seeded local accounts have no Google
token, so an RSVP there fails at the provider write and rolls back.
The selected response remains pressed while a save is pending. Recurring invitations ask
for `This event` or `All events`. Failures keep the card in place and report a retryable
error; offline responses are not sent. Cancellation and response/proposal notifications
do not offer RSVP or Join. Disconnected, ambiguous, and syncing states explain why an
action is unavailable.

`Open in calendar` focuses the current occurrence, even if its date changed. It retargets a
Calendar split that is already open; otherwise a click replaces the email with Calendar and a
shift-click opens Calendar in a new split beside it, from the inline card and the `.ics` dialog.
`View your day` opens a compact agenda without changing the active split; Close returns
focus to its trigger. Each meeting appears once across the viewer's own and linked inboxes
(matched by canonical meeting UID, unwrapping Exchange's `vCal-Uid`), with the invitation's
copy in its time slot highlighted and marked `This invitation` (also on a shared event's card after `Add to
calendar`). A `This invitation` line with the email's own time stands above the list
instead while no such row is there: an unreadable time, the calendar unavailable, offline or
syncing, the copy past the first 20 events, or an email whose time differs from the copy
(a proposal, or an update the calendar has not synced yet; the copy stays highlighted). Busy overlapping events are labeled, while
cancelled, declined, and free events do not count as conflicts. Calendar 12/24-hour preferences apply to
already-open invitation cards as well as the calendar view.

Outlook cannot remove Teams from an existing event. In the editor of a writable
Outlook event you organize, the conferencing choice offers only the event's
meeting and `No meeting link`. Turning Teams off disables Save (Enter and the
recurring Save menu too) and shows a notice with `Undo`, which turns Teams back
on and returns focus to the conferencing row. An older event that carries both a Macro call and Teams opens on the Macro
call and offers the calendar's choices: a save that keeps the call leaves Teams in place,
choosing Teams drops the Macro call, and turning the call off shows the same
notice. `Replace without meeting`, after the notice at the end of the fields,
previews a replacement that carries the editor's unsaved changes (title, time, description, location, guests,
reminders, repeat rule) without Teams; nothing is saved to the old event. For
recurring events, it asks for Apply to this event or Apply to all events before its preview.
A time or repeat change on the whole series drops its changed and cancelled occurrences, as Outlook does;
otherwise occurrences still showing the series' value take the edit, and guests
added or removed on the series are added to or removed from every occurrence. Check the
cancellation/reinvitation acknowledgement before `Replace event`; focus then
moves to `Done` once the replacement completes, or `Continue replacement` while
it is still under way. `Done` closes the editor and focuses the new event's chip
once the calendar draws it. The old
invitation is cancelled after the replacement is prepared; guests receive a new
invitation and must respond again. Closing the dialog before confirming discards
the preview. There is no other entry point: Google events remove Meet with an
ordinary save. `Check progress` and `Continue replacement`
resume that saved operation after an interrupted response. Recovery continues when
the dialog closes. A conflict offers links to review both copies in Outlook; do
not create another copy while the existing operation is unresolved. Events with
native details that cannot be safely copied are rejected before any invitations.
For an Outlook invitation you attend, `Open in Outlook` below the RSVP controls
opens the actual occurrence so you can clear your own response there.

Calendar's New menus explain Event, Call, and Booking link with icons and muted descriptions. Call and Booking link keep their existing feature gates. Booking link opens the personal Scheduling workspace with an unsaved link editor; canceling creates nothing. The URL request is consumed once after the profile is ready.

On touch, Calendar workspace controls use the shell's floating islands with its
safe-area gutter. Calendar navigation uses the shell's left `NavigationSheet`.

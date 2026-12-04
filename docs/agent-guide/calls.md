# Calls

## Calls — `/app/calls`

The Calls list starts with the Calls `TutorialRow` (from `features/video-tutorials`) once that video is in its catalog; it sits outside the virtualized rows. Its buttons carry `data-owns-enter`, as every tutorial entry's do, so Enter on one plays or dismisses the tutorial instead of opening the selected call. Enter on a button beside the list, such as Filter, Search calls or the selection toolbar's Actions and Clear, presses it too; after a click on one, while the list shows calls, an arrow, j, k, Home or End brings the keyboard back to the list, so Enter opens the highlighted call (a button in a pane with keys of its own keeps focus).

Above 720px on desktop, a collapsible sidebar starts with the shared outlined `New` button;
`Search calls` is in the list header. The sidebar also holds
the views `All` / `Missed` / `Unattended`, a `Type` section (`Internal` /
`External`; External means at least one guest without a Macro account joined),
a `Channels` section listing channels seen in loaded calls, and `Tags`. Choosing
a type, channel, or tag shows only that one; choosing it again clears it. These
refinements carry across the three views. The desktop header uses one row:
title, an outlined filter group, a view-options group, `New`, and an expandable
Search icon. Command-F expands and focuses search; Escape leaves it with the
query kept, and Close clears it and restores the icon. Touch keeps pill tabs and the header search. Above 720px on touch, the Calls
list stays left of an empty or selected call preview, and Show sidebar opens
view/filter navigation in a sheet. Ordinary selections remain in the preview.
`New call` opens a menu with `Start an instant
call`, `Call a channel or contact`, and `Manage call links`. `Start an instant call` opens `/app/meet/new`
without creating a meeting, the same setup reached from `New Call` beside
Calendar's `New event` or `Create` → `Call` (`C C`). Scheduled calls are created
through Calendar and can be shared with people who do not have a Macro account.
Verify signed-in joins for both instant and scheduled links with
`enable-programmatic-calls` on and off: the app's empty POST must work even
with its `Content-Type: application/json` header. Guest joins send a JSON body
through the separate public endpoint.
The channel/contact option opens the recipient picker. Starting a channel call
connects the creator without waiting for recording, transcription, or recipient
notification delivery. Verify that a second participant still receives the ring
and can join, and that leaving immediately does not leave a recording running.
Join actions target the selected live call ID. If that session ends, Join and
recovery show an ended-call error instead of starting another session. Leaving
while others remain and then joining keeps the same call history entry. After
the last participant leaves, a scheduled call rejoined through its link before
its scheduled end (when its last session ended inside the slot, from 15 minutes
before the scheduled start) resumes as the same entry in a new room; otherwise,
and for channel and instant calls, use Start call or Call again to start a new
entry.
Check a stale incoming notification and a disconnect during permission setup:
neither may create or join a replacement call. These joins work for signed-in
human sessions with `enable-programmatic-calls` off as well as on.

Channel navigation uses `open_call_tab=<callId>` to show a selected call's
waiting room without joining, and `open_call_tab=true` to return to its call tab.
The waiting room retains that session across channel history restoration and
failed joins, including on native. A failure stays with its selected session;
opening another waiting room does not show the earlier failure. An already-joined
return keeps the native live-surface behavior.
A refused Join distinguishes another connecting or active call from an ended session.
Explicit Join uses `join_call=<callId>` for a selected call,
`join_call=true` to look up a live session without creating one, and
`join_call=start` only for an explicit new-call action. Each join intent is consumed
once. A retry retains the original call ID, including after a Start request
allocated a session but media connection failed. If Start timed out before its
response arrived, Retry waits for that request instead of sending another Start.
If the response was lost, Retry only looks up and joins an existing call.
Native token skipping also requires the selected session to match the native call.
The `call.join` trace records the intent, source, session ID, and outcome.
Its `call.lookup` and `call.token` phases share the trace with the HTTP request;
media connection also runs in that trace. No RTC tokens are recorded.
The desktop Chat sidebar also lists active channel/DM and quick calls above
its conversation sections; see [Chat's Live section](channels.md#live-calls-above-the-desktop-sections)
for joining, dismissing rings, ordering, and touch behavior.
Recordings, transcriptions
and summaries appear here; empty state notes "Calls are available to agents."

Opening a recording uses `/app/calls/call/<callId>` inside the Calls view,
with one breadcrumbed header (`Calls > <recording name>`). Choose `Calls` to
return to the list with its search, filters, focus, and scroll position preserved.
The desktop sidebar remains available; choosing a view or filter, or focusing
search, returns to the list. Shift+Enter and Open in new split open the recording
in a second Calls view. Old copied `/app/call/<callId>` links redirect to the Calls
detail without losing the transcript target. Existing `/app/drive/call/<callId>`
links still work. A failed load shows Retry.

The phone floating call pill returns to the media owner's call surface, even
when its channel is already open. Browser calls select the live `Call` tab
without joining again; native iOS and Android calls expand their native call
drawer. The phone pill stays hidden on its own channel, where the composer
banner offers `Return to call`. Away from that channel, its left action fills
the pill's inner height with equal top and bottom insets.

### Playback and audio settings

Open **Audio settings** with the caret beside the microphone on desktop or
phone. The phone opens the shared drawer with microphone selection, noise
suppression, and Speaker selection only when `HTMLMediaElement.setSinkId` is
available. iOS Safari/WebKit does not expose that output-routing API: use the
device's system sound controls instead. Native channel calls use their own
Speaker/output controls in the call drawer.

For per-person playback volume, use the speaker button on a remote participant's
tile. Desktop opens the existing vertical slider; supported phone browsers open
a horizontal slider in a drawer. Moving it changes only local playback, never
the participant's microphone. iOS Safari ignores media-element volume writes,
and native calls own their audio, so neither shows this browser slider. Check
0%, an intermediate value, and 100%, plus closing/reopening and leaving the call.

Call join/leave chimes are separate: **Settings → Notifications → Sounds → Call
sounds** remains available on phones and desktop. These cues are supported in
browser calls, not native CallKit sessions, as described below.

### Join and leave sounds

Browser calls play a clear two-note ascending chime when you or another
participant joins, and a descending chime when someone deliberately leaves.
Both last under half a second. Joining an occupied call plays only your own
join chime. Reconnects and recovery rejoins stay silent.
Cues arriving within 1.5 seconds share one sound, including rapid leave/rejoin
cycles. Suppressed announcements are remembered, not queued for later playback.

**Settings → Notifications → Sounds → Call sounds** is on by default, independent
of the notification-sounds switch. Join and Leave preview buttons play the fixed
cues. The shared volume slider and quiet-hours schedule apply. Guest browser
calls use the default settings because they have no signed-in device profile.

Call cues follow the speaker selected in the call controls; notification sounds
and settings previews still use the system-default output. Outside a call, or
with no speaker selected, cues play without taking the device's audio session,
so music or podcasts from other apps keep playing on iPhone. Mouse, touch, Enter,
and Space activation unlock call audio only while a browser call is starting
or running and Call sounds is on; the Join or Start tap itself unlocks it. When
the call ends, audio suspends after the leave chime, and it also suspends while
the page is hidden, resuming for the next cue or tap. The player lives in the
call provider rather than around each call: the leave chime plays as the call
state clears, and the player holds no audio context until a call unlocks it. A
browser that cannot resume audio promptly drops the cue rather than replaying
it on a later click.

`Call/primitives/call-sounds.ts` exchanges explicit visit announcements over the
room's reliable data channel; RTC roster changes never make sounds. Announcements
are best-effort: crashes, abrupt tab closure, legacy clients, and native CallKit
sessions do not announce departures or joins. Native channel calls need a bridge
extension before they can send or play these cues. Do not infer a leave from a
missing participant, because recovery uses the same RTC removal events.

Incoming channel-call ringing keeps its original 30-second deadline when duplicate
start events arrive. Expiry, answer, decline, and end resolutions silence every
tab and prevent delayed starts from restarting that ring, including answers on
another device. Resolved calls also reject late system notifications, including
notifications waiting for a caller name. Late starts cannot restore an ended call
to the active-call cache; answered or declined calls can still remain active.
Ring coordination owns the deadline and joined-state checks;
the audio loop only repeats the phrase while that ownership remains active.
`call.sound.play` traces record the cue kind and count; incoming rings also carry
the opaque call ID, a scheduled outcome, and the audio-context state. Scheduling
a ring does not prove audible playback, especially while the context is suspended.
Remote participation playback nests `call.sound.play` and
`audio.cue.play` under the presence receive span. The audio span distinguishes
scheduled playback from audio that was not ready.

To verify, join one browser call from two participants. Check each self join,
the first participant hearing the second join, and both sides of a deliberate
leave. Rejoin deliberately, then interrupt and restore the second connection:
recovery must not play a leave or another join. Turn Call sounds off on one
participant and confirm the other participant still hears announcements.
Also select a non-default call speaker and check that both cues play there,
while notification previews stay on the default output. After reloading, join
with Enter or Space to check keyboard-only audio activation.

### Saved call detail

On desktop the header keeps the breadcrumb, the call's More menu, Call again before Ask Macro,
combined Share/copy-link control, and the details toggle. Calls and Drive use the
same More menu for call actions, including rename, recording download and delete.
The channel appears above the title, with the
participant avatars before the start/end time range. Call again keeps its existing
availability checks in the header; active calls retain Join call below the title.
The existing tag picker sits below the title metadata and uses the call's property tags. The recording
precedes the stored summary and read-only Call chat. Summary headings are the
stored Markdown, not generated client-side sections.

The full-width top bar stays above the content, with the standard details toggle.
Details opens in the existing floating popover below the header, without
Transcript/Details tabs. On touch it uses the standard details drawer.
At call-column widths of 1108px or more, a 480px Transcript card sits beside
an at-most-720px player, with the existing 28px section gap. The centered group
caps at 1308px including 80px of page insets, preserving the original 800px
content wrapper's player width. The threshold leaves at least 520px for the
player; split panes switch independently of the window. Identity spans the
group, aligned to the video's left edge. The left column scrolls through
the player, Summary and Call chat while the transcript stays in view and scrolls
internally. The card uses the next Layer surface depth, the player's corner radius,
a light-theme inset edge and shadow (dark stays unchanged), and an inset Sync surface in both themes. Details floats over
the card without changing its scroll position or follow state. There is no separate
Transcript header button. The card fades and slides into wide layouts while the player animates from its
previous width and position over the same 240ms curve, rather than jumping to its
narrower width first. Reduced motion disables both entry animations.
Fullscreen opens the recording workspace with the same video and transcript.
The player's Transcript toggle hides or shows the right panel until fullscreen
exits; narrow HTML fullscreen uses a right overlay. Native iOS video fullscreen
remains video-only. Playback, seeking, manual follow and Sync retain their state.

Transcript rows show a flush-right recording time, with the active waveform to its left; long speaker names truncate and reveal the full name in a
tooltip on hover or row focus. Click or press Enter on a row to seek.
The active line reuses the live-call waveform and its bar timing on desktop,
driven by recording playback. It stays still when paused, on phones, or when
reduced motion is enabled. Playback follows the transcript until the user
scrolls away; Sync to video sits on an opaque floating pill above pinned or phone
playback and returns to the current line. Authorized chat messages
appear inline at their recorded moment. Details keeps owner, dates, duration,
status, channel, team sharing, properties, activity and references on their
existing permission-scoped readers. Only team sharing has a card, always visible below metadata with no collapsible
Sharing section; other sections use the shared floating-detail rows and standard
dividers, matching other entity detail popovers.
After a call ends, only its starter can change team sharing. Other viewers see
the current state and an explanation naming the starter, not a disabled switch.
Until a display name is available, the explanation says only the person who
started the call can change sharing; it never substitutes their email.
An editable switch stays disabled while its change is pending.

Below that threshold, medium-size Summary/Transcript tabs sit below the recording.
The inline transcript list has no horizontal padding, aligning its row edges with
the tabs and Summary. The tab selection and one mounted video/transcript survive resizing in either
direction. Summary has an AI icon before its tab label and wide-pane heading;
hovering or focusing either shows “Written by Macro after the call” in a tooltip, rather than
a separate credit line. The credit remains the Summary tab's accessible description
on touch, where tooltips stay disabled. Details starts closed and
floats over content without moving it. Playback remains reachable in a pinned bar
after the recording scrolls above the viewport. Its width follows the left column
on wide panes and the centered content column on narrow panes. Show video returns
to the recording; all controls drive one media
element. Chat jump chips use message time relative to recording start and appear
only within the known recording duration. Attachments retain their usual cards.
There is no caption control without a caption track or synthetic speaker video
layer over the recorded composite. After 2.5 seconds of idle playback, controls
slide down by their own height and fade out over 240ms, and the cursor hides,
including in fullscreen. Only transform and opacity animate; the page stays still.
Movement, focus or touch brings them back; pause, control hover, control focus and
open menus keep them visible. Reduced motion uses only the fade. Speed uses a dropdown, and volume opens a vertical slider above the mute
button on hover or focus. Clicking the icon still toggles mute. Both sliders keep
white thumbs across themes. Dragging the volume thumb, clicking its track, and
arrow keys update native volume immediately without closing the popover.
Clicking the picture toggles playback without intercepting controls or overlays.
On touch, the first tap reveals hidden controls; a tap with controls visible toggles playback.

Phones use separate Back, title-menu, and Details header islands. The player
comes before identity, then Summary/Transcript/Chat tabs with the real chat count.
Ask Macro floats above the dock on Summary and Chat. The avatar chevron opens the
participant list. Details opens the same content in the standard bottom sheet. In the scrolled Transcript tab, manual downward
scrolling replaces the navigation dock with the mini player; scrolling upward
restores navigation below it. Search, the keyboard, and leaving the view release
that chrome. No Call again action appears in the phone header.

While a call is in progress, Join call below the title remains available on both
desktop and phone, except when already connected. This is separate from the live
call controls. `call_transcript_id=<segmentId>` seeks the matching segment;
`call_message_id=<messageId>` opens the phone Chat tab and highlights the message.

Check a saved call with recording, transcript, summary, chat and attachments at
1920x1080, 1440x900, 1280x800 and 1024x768, in splits on both sides of the 1108px
call-column threshold, in 680px and 480px splits, and at 390x844 with touch emulation. Cover
Details over the Transcript card, both themes, independent scrolling, retained tab
and playback state after resizing, pause/seek/skip/speed/fullscreen, scroll-follow
and Sync to video, pinned playback, phone scroll direction, Details dismissal,
and switching away while playback chrome is mounted. Also check calls without a
recording, standalone guests, private channel access, owner/non-owner sharing,
a direct link, both old link formats, repeated transcript targets, Calls-list
return, a second split, and Back/Forward.

Saved call route loading records `call.record` and `call.discussion` phases on the
existing view trace. Reading-tab selections record `call.detail.tab`; attributes
contain only the call ID and tab kind, never transcript or message contents.

### Imported Granola meetings

Adding Granola in **Settings → Integrations** (Granola Business or Enterprise
API key) is the only setup; there are no sync controls. Sync needs a
connection that provides Granola's API; one that does not (Macro Connect holds
Granola as tools only) reads **Connected · Meetings don't sync**.
Within about 30 seconds the backend registers a Granola webhook at the widest
scope the key allows, and removing or disabling the connection stops sync. Notes
whose first summary is generated, edited, or shared after that are imported as
private calls about a minute after Granola finishes the summary, and appear in
Soup lists without a refresh. For users the backend flag
`enable-granola-backfill` opts in (off by default), earlier notes the key can
see are imported too once the webhook is registered, newest first, 10 notes at
a time, with up to 4,096 continuation pages per traversal. Deleted notes are
skipped, and a note already imported by a webhook
updates the same call rather than adding one. Connecting Granola again repeats
that backfill without duplicating calls. A meeting without a transcript is
dated by its calendar event, else by when its note was created. Imported calls appear
in `All` and `Attended`, never in a channel's `Calls` tab, and open in the
normal call detail with title, summary, attendees
(shown as guests), and transcript but no recording. Their importer can share
them with the team (Share → Team access, or the Details card) like a channel
call; a shared import then appears in teammates' call lists, as does one shared
with a channel they are in. Rename and delete do not apply to imported calls
yet. Webhooks require a public HTTPS cognition callback origin
(`CognitionPublicUrl`); on a laptop stack, expose the webhook path with a tunnel such as Tailscale Funnel.

A channel's `Calls` tab lists that channel's recordings with the same rows, filtered
by the channel id. Its search field matches call names and transcripts in that
channel.

The rail's live waveform opens a 300px popover without leaving the current view.
It shows the call title and duration, current attendees and compact media controls.
The popup and floating player reuse the full call's microphone, camera/background
and screen-audio caret menus, without the full toolbar container.
Open call returns to the existing meeting/channel route. More offers
**Show floating player**, **Copy meeting link**, and **Full screen**. Copy creates the link
only after explicit selection and reports success or failure. More stays available
when copying is its only action. The grouped dropdown opens below More and aligns
to its right edge. Away from the channel's Call tab, the desktop player
starts bottom-right and keeps the pinned participant or screen, regardless of
Layout. A pinned participant keeps their camera/avatar even while sharing;
your own camera pin survives other participants leaving the call.
Unpinning or losing the pinned source immediately restores the default selection:
screen share, speaker, camera, then first participant. Without a pin, speaker
changes wait 650ms to ignore brief gaps, then crossfade over 200ms. Screen shares
and participant departures update immediately. Reduced motion skips both the hold
and the fade; outgoing controls stop accepting input during a transition.
Drag its header freely within the window. The nearest corner glows faintly within
120px, strengthening until both edges reach the 24px snap range. This
edge-anchored success gradient previews the snap, fading
toward the centre with only the two outer edges marked. Release there to ease
into that corner, or elsewhere to keep the dropped position. The indicator
fades over 150ms; reduced motion shows/hides and snaps without animation. Collapse
tucks it back into the rail. **More → Reset position and size** clears saved
size preferences and restores the 336px player to the bottom-right corner.
Resize from any edge or corner; video/screens remain 16:9 and audio retains its
minimum height. Width is capped at 960px, or the available window width/height
when smaller. Width and audio height persist as local preferences; the player
reclamps to the viewport when media or window size changes. Short windows cap
the player's outer height and allow its contents to scroll; only the pointer
that began a drag or resize can update or finish that gesture.
Audio-only calls keep a 144px minimum stage with a neutral 48px avatar and name,
rather than collapsing to a thin row. Channel and standalone
calls navigate and leave through their existing session owner; standalone calls
do not depend on the quick-call feed loading first.

The desktop Chat sidebar also marks live calls on their conversation rows
with a waveform and elapsed time, in addition to its separate Live section.
Your current call uses the waveform as its channel icon and shows live
participant avatars.
Ringing conversations keep their existing Answer and Decline actions; these
use the real incoming-call signal rather than treating every active call as ringing.

### Incoming call banners

On desktop, a ringing channel or DM call also appears as a rounded card centered
at the top of the window on every page of the app's split layout (not a meeting page, where
Join could not open the channel), so it can be answered without opening Chat. It
shows the caller's profile picture (initials when there is none, `?` when the
caller is unknown) and name, one line saying where they are calling
(`Calling you` for a DM, a group chat or a meeting invitation, `Calling you in
#channel` for a channel), and `Decline` and `Join`. The 30-second countdown is a
bar along the card's top edge. These run the same actions as the Chat sidebar
row: `Join` opens the channel and joins that call ID, and `Decline` stops the
ring on the user's other tabs and devices.

Several ringing calls (channel calls and meeting invitations alike) stack like
notifications: the newest in front, two older ones peeking out underneath, only
the front card's buttons usable. Clicking the stack (or the `Show all N
incoming calls` strip under it, which is the keyboard path) fans every call out
below with its own buttons, under an `N incoming calls` label and `Show less`;
the stack folds back by itself once the calls it was opened with are gone.
A call in a conversation that is open on screen (a split, a popover or an
inline preview such as Chat's; not a background desktop tab) is left out of the
stack, since that conversation has its own call controls; it comes back as
soon as the conversation is closed or navigated away from while it still rings.
Cards sit below the macOS title bar, take no focus, and put the buttons below
the caller in a narrow window. Phones and tablets (touch) don't show the stack:
they answer channel calls from Chat and the native call screens, and meeting
invitations keep their own card at the bottom left.
Ring one locally with `window.macroDebugIncomingCall({ channelId, createdBy })`
in a dev build (`macroClearDebugIncomingCalls()` clears them), and a meeting
invitation with `window.macroDebugMeetingInvitation({ createdBy })`. A new call
is announced to screen readers; an open stack taller than the screen scrolls.

Only the current call's desktop Chat sidebar row, channel-header duration pill
and app-rail item use live waveforms; all other call and phone surfaces use the
original static icon. Live waveforms animate only while someone in the joined
call is speaking, using the same speaking state as the participant tiles. Silent calls, other live calls
without speech data, and reduced-motion preferences show a low, even five-bar
resting mark. Speech eases into the existing waveform loop and settles back to
that resting mark when speech stops.
Speaking participants have the same success-colored ring in tiles and the
filmstrip, the Participants roster, header/sidebar avatar groups, and the floating
player. Avatar groups without a matching joined room have no speaking ring.
Browser calls sample existing microphone tracks for quieter speech, with a
250ms release hold between syllables; muting clears the indicator immediately.
This visual-only detector changes no microphone gain, noise suppression or
transmitted audio. It retries after returning to the tab or starting a microphone.
Unavailable analysis, including temporarily unsubscribed tracks, falls back to
LiveKit speaking state. Background noise can also activate this audio indicator.

### Calls whose discussion is a channel thread

With the `enable-call-channel-thread` server flag on for the caller, a new call in a channel stores
`channel_thread` as its discussion, and `CallRecord.discussion` says so. Past channel calls, calls
already running, and calls with no channel keep `call_chat`, and behave as described elsewhere here.

While a call is active and you have not joined, a compact **Call in progress**
card stays above the composer with a light success tint, live duration, attendee
avatars and **Join**; both themes keep the normal readable text rather than a solid green fill.
The channel header also shows attendees, duration and Join. The live status pill
opens the call tab: its pre-join screen when outside the call, or the live view
when already connected. Clicking that pill never joins automatically. On phones, Join is
a success-colored phone icon and the compact card keeps up to three avatars. While you are in
the call, Messages shows the live waveform/duration chip instead of a Return button. Joining uses the
existing call action; no call is started merely by opening the channel.

In the channel, the call is also a row at its start time: `<name> started a call`, the call time, live
avatars and **Join** for viewers outside the call, with the thread collapsed under it, which replies like any other thread.
When it ends the line says how long it lasted. The join card remains above the
composer while the viewer is outside the call, independent of scroll position.

In the call, the panel opens on desktop and tablet, closed on phones. Its first tab is **Chat**.
On phones, Chat and Participants fill the shared sheet's tab row; Participants keeps the attendee count. The sheet opens at 65% height. It shows the channel up to the call's row, opened on the call-specific chat illustration at the default 192px size and “Start the conversation.” when the thread is empty
and at the newest message otherwise. The composer shares the messages' horizontal inset
in both docked and overlay panels while keeping its bottom spacing. The composer opens as a plain message input bound to the call discussion. Reply
mode appears only after choosing Reply on a message, with target navigation and
**Stop replying** available; closing or sending that reply returns to the plain
call composer without replacing its editor. The call root remains above the conversation;
replies show root-style avatars, names and times without thread rails or indent.
This is presentation only: nothing posts top-level from the panel. A popup counts top-level messages
others have sent to the channel since you joined, and **View** swaps to the Messages tab with the
call still connected. On the meeting page it navigates to the channel.

Channel members connected to the call are notified of its thread's messages like followers, so a
message sent in the call chat pops up for everyone else on the call, even before they post in it.
The call's root accepts replies and nothing else: no edit, delete or reactions. On a call's record
the chat is read-only; its contents require channel read access. Deleting a record leaves the thread
in the channel.

To verify, turn the flag on for your test user in PostHog, start a call in a channel from one account,
and open the channel from a second. Check replying from each side, a quote reply inside the thread,
that a message sent in the call chat notifies the other person in the call, and that ending the
call updates the row.

While you are in a call, a green phone button (`Return to call`,
`data-sidebar-next-item="active-call"`) sits at the bottom of the desktop rail,
above Settings. It opens the channel's Call tab, or the meeting page for a quick call.

In the native iOS call drawer, the horizontal participant row excludes the person
shown in the large video. While holding or scrolling the row (including momentum),
the displayed primary and row membership stay fixed; speaking indicators still
update. The latest primary and membership update together after scrolling settles,
preserving a surviving participant's position where possible. Verify that dragging
does not pin someone, tapping pins the displayed person, and a participant who
leaves during a held touch cannot be selected. Exercise speaker changes and
departures during row gestures on a physical iPhone as well as the simulator.

Leaving a native iOS call is final. The drawer's **Leave** and CallKit's end
button both end the CallKit call, its LiveKit room, the drawer and PiP, even
when the native session has already lost track of the call. PiP and the drawer appear only while a call is active, so
restoring a PiP left over from an ended call dismisses it instead of opening
an empty drawer. A call the user left is never rejoined automatically: a
native snapshot that still reports it is ended natively, and only tapping
Join in that channel lets the call back in. A CallKit answer handled more
than 60 seconds after it was fulfilled is dropped rather than joined. Verify
on a physical iPhone that Leave from the drawer, from the lock screen, and
right before backgrounding the app each end the call without a PiP or drawer
returning, and that tapping Join afterwards still rejoins a call that is
still running.

In the iOS app, a signed-in member's quick calls and meeting links run on the
same native CallKit session as channel calls, so they keep going while the app
is in the background; iOS suspends the web view's own media there. Signed-out
guests, the web, desktop and Android keep browser media
(`meetings/core/meeting-media-path.ts`). So do channel-linked meeting links,
which may reach people outside the channel; such a call still drops in the
background unless it is joined from the channel itself. The native call is keyed
`meeting:<callId>` instead of a channel (`Call/native-call-key.ts`), so the
channel lifecycle ignores it and opening the drawer or PiP returns to the
meeting page. That page shows the meeting's chat with **Open call** and
**Leave** behind the native drawer, which it opens on arrival; ending the call
from the drawer or CallKit leaves the meeting like **Leave**, without ending
whichever call replaced it. A joined meeting holds off automatic reloads; if
the web view reloads anyway, the call island's Leave still ends the orphaned
native call. A meeting that may ask
for recording consent keeps browser media (see Recording consent). Native media
starts with the microphone on and the camera off, so the waiting room offers
no device choices there and says so instead, and asks for no microphone or
camera, even while sign-in is still loading; mute or turn on the camera on the
call screen. `meeting.join` records `call.media.path` (`native` or `browser`).
Verify on a physical iPhone: start a quick call and join a meeting link, open
another app for a minute, and come back still in the call; reopen the meeting
from PiP and from the drawer's thumbnail; and end it from the drawer.

Native call logs go to the unified log (subsystem: the app's bundle id,
category `CallKit`) at notice level, so they survive on the device. Collect
them from a connected iPhone with
`sudo log collect --device-udid <udid> --start '<time>' --output calls.logarchive`
and read them with `log show --predicate 'category == "CallKit"' calls.logarchive`.
They never contain identities, names, or device names; participants appear
as LiveKit SIDs. The app's `call_action` analytics record `callId` on `joined`
and `left`, what started each join (`trigger`: `user`, `deep_link`, `restore`,
`auto_rejoin`), and why each leave ran (`leaveReason`: `user_initiated`,
`native_ended`, `join_cancelled`, `stale_native_session`).

If a recording fails to play, reload the page to obtain a fresh recording link,
or use **Open or download recording**. The playback warning does not assume
that the failure is caused by an unsupported media format.

Where a call shows the block header's "…" menu (Rename, Delete), that menu
also offers **Download** when the call has a recording. It saves the recording
under the call's name with the recording's extension (`<name>.mp4`), through the
same download flow and confirmations as Drive files.

### Call links and guests — `/app/meet/join/:shareToken`

These routes require `enable-quick-calls` for both signed-in users and guests.
In Calendar, create an event with `Macro call` selected (the default).
The composer waits for the quick-call flag to load before choosing its default.
Saving creates the call and includes its link in the invitation;
the room starts on the first join. Use Calendar to edit the event or invite guests.
Teammate rings require a live call; selecting teammates during new-call setup
sends invitations after the call connects.

`New call` → `Manage call links` lists your standalone links with `Join call`, `Copy
link`, and `Revoke link`. Revocation prevents new joins; it does not delete calendar
events or disconnect current participants. Each active channel call also shows its
URL and `Copy link`. A channel call's link stops working when that call ends.

Guests can use standalone meeting links without a Macro account. Links to channel
calls only admit signed-in Macro users; visitors without an account see a sign-in
prompt instead of the guest name form. Inside a channel call, the shareable link is
created on request via `Get shareable call link`.

New calls use `/app/meet/new`; shared links open setup at
`/app/meet/join/:shareToken`. A successful connection replaces the URL with
`/app/meet/:shareToken` without restarting the call. For signed-in participants,
hangup opens the call record when the server confirms the call ended (the last
participant left). Leaving an ongoing channel call opens its channel; leaving
an ongoing scheduled call opens Calendar. Ongoing instant calls return to Calls.
Guests return to Macro without opening a private call record.
An unexpected disconnection returns to setup so the user can retry.
Opening or reloading an in-call URL returns to setup and requires a deliberate
join; existing shared links continue to work.

Guests enter `Your name`, choose their microphone and camera preferences, and
press `Join call`. Setup requests microphone permission and waits until that
prompt finishes before requesting the camera, then previews video locally;
sharing starts only after joining.
Permission denial leaves the affected device off and still allows joining.
A level meter under the preview lights as the microphone picks up sound
(`Speak to test your mic`); muting it empties the meter and shows `Mic is off`.
Shared-link setup shows the people currently connected, with avatars, names, and
an attendee count. It refreshes every 15 seconds while setup is open; guests see
this only for standalone links. Empty calls show `No one else is here yet`; a
failed roster request leaves joining available. Transcription agents and past
attendees are excluded.

The preview and full-width join button retain their size while joining.
The call runtime preloads while setup is open. New-call setup also reserves an
empty room, without starting a meeting, recording, or invitations. Leaving setup
cancels that reservation; abandoned rooms expire after five minutes. Starting
still works if preparation fails or expires.
Entry waits for the room connection;
teammate invitations continue afterward. For a newly started call, transcription
and recording start in the background instead of delaying join credentials.
Copying the meeting URL is available after joining, in the in-call header.

The creator presses `Start call`; invitees press `Join call`. Loading the page or
completing authentication never joins automatically, including old `?join=true`
URLs. `Back to Macro` exits setup.
Channel-linked calls require sign-in. While authentication is loading or the
viewer is signed out, setup must not request microphone or camera access; the
guest name form is available only for standalone meetings.

The call page shows a recording/transcription notice under Join and, when the
call's owner asks, asks for consent after joining (see
[Recording consent](#recording-consent)).
It uses the normal call controls
for audio, video, device selection, screen sharing, and effects. `Leave call` uses
the destinations above after the server confirms whether the call ended.
Check channel, scheduled, and instant calls with another participant remaining
and as the last participant, including at phone width. During a delayed leave,
the page shows `Leaving call…` without flashing setup; navigating elsewhere must
not be undone when cleanup finishes. Inline channel call controls return to
Messages on leave and stay in the channel, even when that hangup ends the call.
`Copy Meeting Url` is available during the call.
Rejoining from a new page waits for the prior page's pending leave cleanup before
requesting another connection, so a slow leave cannot disconnect the replacement.
Leaving the last participant archives the session first and tears down its media
in the background, so the next call does not wait for that room to be deleted.
It keeps its label and shows a checkmark for a few seconds after copying, then
restores the copy icon.

Guest access is limited to the call room and its live text discussion; joining does not expose the channel or grant
anonymous access to saved transcripts and recordings. Guest names are preserved in
the host's call history. Signed-in attendees receive access to that session's saved
call without gaining access to the channel.

Live call discussion follows the call's stored type: a channel thread opens the
channel call panel, while `call_chat` opens the call's own chat. Quick and
scheduled calls use `call_chat` for both signed-in participants and guests.
Guests can send text, quote replies, react, and edit or delete their own
messages in the same chat as signed-in participants.
Deleting the first call-chat message leaves later replies and the chat available.
The guest composer is the shared `ChannelInput`: its text posts and quoted
replies appear in the same `MessageThread` as signed-in messages. Guests cannot
add mentions, attachments, or anchors. A guest's reactions and edits appear to
signed-in participants; a guest can edit or delete only their own messages.
Quoted account messages show the sender's profile name on both sides. Guest
responses carry opaque participant IDs, while signed-in quotes retain normal
account IDs. Keep a signed-in chat open while a guest sends, reacts, edits, or
deletes; the changes should appear live. Closing and reopening the chat refreshes
the thread.
A guest never receives Macro markup for things they cannot open. Have a signed-in
participant send a quote reply, a pasted message link, a document mention, and a
person mention: the guest sees the quote rendered and each reference as plain
text with its name (a person as `@name`), never raw `<m-…>` text or a **No
Access** chip. Web links stay clickable. On desktop the guest composer has no `+`
menu; on phones `+` opens text formatting only.

The join screen, in-call participant tiles, and incoming direct-call badges use
profile pictures; initials are the fallback when no photo is available.
In-call grid tiles fill their cell but are never wider than 16:9. A staged camera
or screen retains its track's aspect ratio; pinning uses the same fixed-size
strip as Speaker or Sidebar, without remounting tracks. Short Sidebar stages
shrink strip tiles to keep every participant accessible. Hiding the strip also
hides non-stage screen shares without stopping their tracks. Unpin restores the
selected layout. Check landscape and portrait cameras, shares, and 3–6 people.
Participants with the LiveKit `macro.program` attribute show an **Agent** badge
beside their name on video tiles, screen shares, and in the Participants list,
including on phones.

The join screen has microphone, camera, and background effects buttons over the
preview, with pill selectors below for microphone, speaker, camera, and
backgrounds. The background button over the preview toggles the selected effect
off and back on; when no effect has been selected, it enables Strong blur.
Backgrounds use a simple menu with None, Light blur, Strong blur, and image upload
(JPG, PNG, or WebP, up to 10 MB). None, Light and Strong show the same room
illustration, with only the room blurred and the person kept sharp.
Background pickers share five device-local recent uploaded images. Selecting one
moves it first; hover/focus Remove or press Delete/Backspace to remove an inactive
image immediately. Removing the current image asks for confirmation, turns the
background off, then removes it from recents. Cancelling preserves both. Uploads stay usable if optional
IndexedDB storage fails. Selected devices and backgrounds carry into the call; unsupported browsers use
the system speaker. If a background cannot be applied, the camera stays off
until the user retries or chooses None. The screen uses a gray join
button. In a channel's Call tab, the header shows the live waveform and duration,
then an icon-only meeting link and Invite. Below 560px of header width, the
duration pill hides so the channel title and tabs retain room; Call tabs, join
cards and the app's live-call entry remain available. The link is fetched only when copied.
Active phone calls fill the viewport and retain Back, channel title and live status.
The speaker button sits before the live time in channel and standalone call headers.
It opens Audio output with the available routes and a check on the active one.
Native channel calls use their system routes; connecting or removing a headset updates
that check and the native video speaker toggle. Browser calls show the button only
when `setSinkId` supports output selection, using the same Speaker devices as
call settings. Older native builds without the route commands hide the button.
The header shows the current local time before the call name. Owners can click the name
to rename it, then Save or press Enter; Cancel or Escape discards the edit. Guests and other participants see a
read-only name.

Join-preview and in-call controls use the standard Macro icon buttons.
The full and compact call bars keep split and standalone controls at the same
outer height (40px and 32px respectively), including each split frame's border.
Desktop popover and floating-player controls use 14px glyphs, including their
reaction and leave actions, without shrinking buttons or carets. Main and phone
controls retain their existing glyph sizes. In a
call, one floating-menu surface with a hairline edge, soft shadow, 8px padding
and 8px gaps contains the recording pill, mic, camera, screen sharing, Reactions, More and Leave. The chat toggle stays outside this panel. The microphone and camera
are split buttons (`ButtonGroup`): the left half
toggles the device; when muted or off, both segments use the subtle danger
fill and failure ink. Browser-blocked devices instead stay neutral with a muted
slashed icon and amber warning badge. Their label explains browser settings;
pressing the badge or button retries, and device menus stay available. Retryable
permission prompts use the browser's capture request. Denied access opens brief
browser-specific instructions with Try again; the macOS app also offers Open System
Settings for that device's privacy pane. A pending camera request does not block
microphone actions, or vice versa. Failed capture recovers after permission changes
or returning from system settings, without reloading; stale calls cannot recover.
Help stays anchored to the selected device. Cancel or Escape returns focus to that
media button; clicking outside preserves the newly focused control.
Only successful capture clears a previously failed device's warning. Connecting controls remain neutral and
dimmed. The caret
opens a settings menu above the toolbar on click only; hovering opens nothing.
**Audio settings** lists microphones, speakers (when the browser can choose one),
and a noise suppression switch with its label on the left.
**Video settings** lists cameras and the background effects as tiles: None,
Light blur, Strong blur, Recent images, and Upload in one even grid. In-call blur
tiles show independent live previews of your camera with the same background
processor while the menu is open (8fps on its canvas fallback); they never modify your published
camera. Off, denied or unsupported cameras show a neutral effect tile. Screen share is
also a split button: the left half starts or stops sharing (pressed while
sharing), and **Screen share settings** holds **Share audio**, off by default,
saved per device, and locked while sharing. Its disabled row stays focusable:
hover or keyboard focus explains “Stop sharing to change this” or, while
connecting, “Available once you've joined”; the description is also announced
to screen readers. The compact row aligns its speaker
icon, title and switch on one line. With it on, the browser picker offers
tab audio (and system audio where Chromium supports it), and other participants
hear it alongside microphones, even away from the Call tab. Leave call is a
separate button. On desktop and tablet the control bar's first button, before
the microphone, is the **recording pill** (`CallRecordingPill` in
`CallControls/CallSharingMenu.tsx`): a steady red dot (it never pulses), then
where the recording goes, **Share with team**, **Share with channel** or
**Keep private**, for whoever may change it, or **Recording** for everyone
else, and a caret that flips while its menu is open. Its **After the call
ends** menu offers **Share with team** and **Share with channel** for
channel-thread discussions, on meeting pages too; legacy call-chat and
standalone calls retain **Keep private** rather than promise channel access.
Where the row has no room for the name (a stage under 704px, or under 880px
beside a meeting's **Copy Meeting Url**), it folds into the pill's tooltip and
accessible name (**Recording: Share with team**), and a compact bar keeps only
the dot. An unrecorded call's pill shows the destination's icon instead of the
dot (**Call sharing: Keep private**). It locks while saving. Phones keep the
sharing control in the bottom island, showing Team, Channel or Private with the
corresponding icon and a caret, with the same menu choices.
Desktop and tablet keep the device settings dropdowns. The phone call's sharing
control uses the shared bottom drawer; its media buttons are single-tap toggles
without device carets.
The sharing icons align with the option titles, with short descriptions below.
Click outside or press Escape to close and return focus to the opener. The
controls also work by keyboard and touch.
The floating mobile **New** action is hidden while the call view is open and
returns when you leave the call view. Phone calls also hide the app's bottom
navigation and channel Invite action, but keep the channel header island visible.
Invite returns when you leave the call tab, including in the block-hosted channel
header; Invite remains available on setup screens, desktop, and tablets. Back
returns to the app without hanging up; when a channel has no navigation history, Back opens its
Messages tab instead. Only **Leave call** ends participation.

On desktop, pin a participant, yourself, or a shared screen to take the stage; see [Pinning call tiles on desktop](#pinning-call-tiles-on-desktop). A phone tap does not pin; hold a tile for its Pin/Unpin menu.
A talking participant has a success-colored border above their video or avatar.
Camera-off tiles are flat and show a neutral initial, never a profile-color gradient.
In desktop Auto layout the self view floats at the bottom-right beside the controls,
or above them while chat is docked, unless pinned. Grid, Speaker and Sidebar keep
the self view in a grid or strip tile. Alone, your tile fills the stage in every layout. Muted icons sit beside the participant name.

A shared-screen chip leads with its screen icon, then the presenter's avatar
and name. A hidden-participant speaking chip uses the same order with a waveform; the
presenter's tile also carries a screen icon. Local sharing shows **You're sharing
your screen** and **Stop sharing** instead of recursively playing your own display.
The call bar uses the vertical three-dot More icon; the live-call popover keeps
its horizontal icon. Desktop **More → Layout** offers Auto, Grid, Speaker and Sidebar and remembers
the choice for later calls. Auto keeps the existing behavior; Grid gives people
equal tiles; Speaker puts the active person or share above a filmstrip; Sidebar
puts that strip on the right. Phones always use Auto.
**More → Hide participants** hides the strip and self view during screen sharing,
leaving a speaking-person chip on the share. It resets when sharing stops and is
not shown without a share. Hover or focus the shared screen to reveal the same
visibility toggle on its bottom edge, or its right edge in Sidebar. The caret
flips while hidden. Grid has no edge caret; its equal participant grid remains
controlled through More. Tracks stay mounted and audio continues.

Desktop **Reactions** beside screen sharing opens a one-row picker with arrow-key navigation.
The picker stays open for repeated reactions; in compact call panes it moves into More.
The live-call popover and floating player offer the same compact reaction picker
and 8px-spaced media controls; the popover header stays unchanged. The player shows incoming
reactions at mini scale, and marks the local preview when the microphone is muted.
Choosing an emoji sends a temporary reaction to the connected room, not
chat history. The emoji pops in, rises gently with a slight sway and fades over 3.2 seconds;
quick repeats start at slightly different horizontal positions. When the
sender's tile is off screen it appears at the stage's bottom-left. Reduced motion
fades in, holds, then fades out without movement or scale. Reactions have no sound and disappear when leaving.

Desktop **More → Full screen**, including the rail popover, expands only the call area.
The call area lays out its stage and initial panel before a single short fade;
reduced-motion settings omit the animation.
The call chat panel stays attached while crossing the docked/overlay width
threshold; its draft, active thread and reading gap survive reflow.
The call provider owns a persistent fullscreen target so a popover action enters
fullscreen during its click before the call route loads. The same item becomes
**Exit full screen**; browser Escape also exits. Call menus and tooltips remain
inside the fullscreen surface. Unsupported webviews disable the action.

Desktop **More → Keyboard shortcuts** opens a four-row call-only popover.
While the call view is open, ⌘D toggles the microphone, ⇧⌘E toggles the camera,
Space holds the microphone open only in the focused call view while muted,
and ⌃⌘F toggles full screen. Non-Mac desktops use Ctrl for ⌘ and F11 for full screen.
Space ignores text fields, editable content, buttons and ARIA widgets. Releasing
Space, losing window focus or leaving the view restores mute; cancellation also
retires permission recovery so a later grant cannot enable the microphone. A
delayed action never mutes a replacement call. These
bindings use the app hotkey registry without changing the global shortcut sheet.

Open **Chat** and **Participants** from the button beside the media controls.
The call discussion reuses the main channel panel and its thread/draft owner.
Its composer says **Message this call…**, has no reply flag, and still posts into
the call thread. Call replies render as a flat list without thread connectors.
The sidebar and phone drawer share a compact grouped section switcher at the top.
**Participants** shows the live attendee count on phones and a scrollable roster, including
you and connected guests but excluding recording agents. Rows show names,
avatars, microphone and camera state, and a speaking indicator. Off microphones
and cameras use the failure color. Known users use the shared user icon:
hover it on desktop or tap it on touch to open the profile card; guests use
the shared avatar fallback.
Signed-out meeting guests see initials for all participants, including account
participants, without account profile-picture requests.
This is the current call roster, not the channel member list. Participant media
controls remain read-only. The roster remains available when chat is unavailable,
without starting message queries.

On phones, the full-screen call puts the self view in the participant grid.
Away from the call, a separate live-call island sits above the phone dock with
the speaker's neutral avatar, call name, duration, mic and Leave. It occupies its
own float region so channel/email composers remain available. It hides with the
keyboard and while the Call tab is open. Tap the name to open the call.
Mobile conversation rows show live duration or inline ringing actions instead of
the normal timestamp; the current call uses a waveform avatar.

A compact bottom island holds microphone, camera, Team/Private and Leave;
Chat is a separate island beside it. Both keep the safe-area gutters and stay
below the tiles. The phone island has no screen-share button or device carets.
The desktop control bar is centered beneath the tiles and the chat toggle sits
at the stage's right edge, including when chat is docked. The toggle uses the
same floating surface and shadow as the pill. Its desktop button matches More:
40px normally and 32px beside compact controls, with a 20px glyph. When space is tight,
the pill shifts left to preserve the toggle and at least an 8px gap; there is no
invisible balance element. The self view stays above the controls row. The
toggle uses the primary button's inverted colours while open; existing
discussion/Work updates retain their badge at the edge.
On desktop channel calls, the meeting-link action lives in the header, not the
footer. Phones retain their channel header islands. Media controls occupy a
separate row below the video, never over it. Controls remain visible while idle;
auto-hide is disabled for now. Header islands also stay visible. Check 320px
phones, safe-area insets, and rotation.

In wide desktop panes, the sidebar fills the call content height alongside the
video and controls, with an opaque `surface-2` fill and rounded corners, without
a border. A soft shadow separates the docked card in light mode; dark mode
stays shadowless. The inset card in a narrow desktop pane uses the same
fill with a drop shadow; the phone sheet keeps its own surface. Tabs, message
hover, composer and empty-state styles remain shared. Drag its divider, or focus
the divider and use the arrow keys, to resize it between 280px and 480px while
leaving at least 320px for the call. It starts at the shared 380px SidePanel width and retains its resized
width when closed and reopened. Below 640px, media controls use the compact
button sizes and the self view joins the grid. Narrow desktop panes overlay the
whole call, controls included, with an inset full-width chat card;
phones use the shared bottom sheet instead of a resize handle.

Desktop has a **Close chat and participants** button beside the tabs.
Dismiss the phone sheet with its handle, backdrop, or Escape; desktop also
closes with Escape. Explicit panel toggles animate unless reduced motion is enabled;
returning to the call mounts the stage and default-open panel in place without animation.
The desktop sidebar stays anchored to the right edge and closes to the right,
without crossing the call area. Closing returns focus to the footer button.
Switching tabs, closing, and resizing preserve the message draft and scroll
position. Tab changes keep keyboard focus on the selected tab instead of moving
it into the composer; reopening retains the existing autofocus behavior.
Message hover actions stay within the chat's scroll viewport. The toolbar wraps
its action groups when the sidebar is narrow, keeping the final actions inside
the visible surface. Check the first and last visible messages while scrolling,
with every action available. Check both signed-in and guest calls.

In the macOS desktop app, Screen share opens Macro's own **Share your screen**
picker (screens first, the main display preselected, then open windows), since
its Chromium has no system picker. Share publishes the chosen source; Cancel
leaves sharing off. Without macOS Screen Recording access the picker says so
and macOS shows its prompt; the user reopens Macro after allowing it. A refused
or failed capture shows its reason under the call controls. Browsers
and older desktop builds keep the browser's own picker. Verify on a Mac by
sharing a display and a window, stopping, and cancelling the picker.

### Call recording settings

A call's owner decides whether it is recorded: the person who starts a channel
call, or the organizer of a meeting (`calls.created_by` in both cases). When a
call starts, it copies its owner's Settings › Calls choices onto its `calls`
row, so changing them mid-call never affects a call in progress. With
**Record calls** off, neither the recorder (egress) nor the transcription agent
starts, so the call has no recording, transcript or AI summary; the call
record carries `recordingEnabled: false` (kept when the call is archived), its
page shows the title, people and chat, and its Transcript says the call wasn't
recorded. `call.started` reports `recording_enabled: false`.

Every join response (channel calls, meetings and guests) carries
`recordingEnabled`, the call's own flag, and `consentRequired`: true only when
the call is recorded, its owner turned on **Ask people to agree before they’re
recorded**, and the person joining is not the owner (they set the policy, so
they are never asked). Settings are read and saved through
`GET`/`PUT /call/settings`; programs may not change them.

Verify on a local stack with Doppler (real LiveKit): with recording off, a new
call's `calls.egress_id` stays empty and no transcript arrives; with it on, the
egress id is set. Join as a second person to see the consent notice.

### Recording consent

`CallContext` reads both flags from the join response before any media is set
up (`Call/primitives/create-recording-consent.ts`). Whenever the call is
recorded (`recordingEnabled`) a **Recording** pill with a red dot says so: the
control bar's recording pill on desktop and tablet (see the call bar above),
and a chip at the top left of the call stage on phones (`RecordingIndicator`),
whose bar has no room for it. Both read **Recording stopped** with a grey dot
for as long as its owner has stopped it; a call that isn't recorded shows
neither (the desktop pill, for whoever may change the sharing, shows only
where the call goes). With `consentRequired` off, media publishes as it always
did and no notice shows.

With `consentRequired` on, in browser call sessions (web, the desktop app,
phone browsers, and meeting links for members and guests on every platform), a
person joins with the microphone, camera and screen share off and sees **This
call is recorded and transcribed** (a centered dialog; a bottom sheet on
phones): "Join to be included in the recording and transcript, or disconnect
to leave the call.", with **Join** and **Disconnect**. Nothing else answers it:
Escape, the backdrop, a drag on the sheet and navigation leave it open, and it
has no close button, so nobody stays in the call without agreeing. The notice
opens with focus on itself, not on a button, so a stray Space or Enter picks
neither. Join agrees and publishes their own defaults: the microphone unless
setup left it off, and the camera if setup turned it on. Disconnect leaves the
call the way the call's Leave does (`useLeaveActiveCall`: a meeting page's
session, members and guests alike, which then offers Rejoin; otherwise the
channel call's lifecycle, which also cancels a join still connecting). While
it leaves, both buttons are disabled, and the phone sheet spins on
Disconnect. Until they join, nothing is published: the
microphone, camera and screen share controls, ⌘D, ⇧⌘E, holding Space and
permission recovery publish nothing, and Join also turns on a microphone or
camera tried meanwhile. A browser full screen exits so the notice is visible.
Consent lasts for that call in this app session: rejoining or recovering the
same call publishes as before, another call that asks asks again, and a reload
or a reconnect before joining asks again. The notice renders in `Root`, outside
the router and inside the meeting sessions it leaves through
(`Call/views/RecordingConsentHost.tsx`). `call_action` records
`recording_consented` and `recording_disconnected`.

Native CallKit/Telecom sessions (the iOS app, and Android 8+ apps with native
calling) capture media natively and are not gated yet: they show the pill but
not the notice. A member's quick calls and channel-less meeting links in the
iOS app run natively, so a meeting that may ask for consent keeps browser
media in the iOS app too: one whose join answer asks, or whose recording is
stopped when a non-owner joins (a resume may ask then;
`meetingMayAskConsent` in `meetings/core/meeting-media-path.ts`). A native
meeting's page shows the pill above **Open call** and **Leave**, kept current
by the recording socket events, and its owner stops and resumes the
recording from it (`meetings/views/native-meeting-call.tsx`).
A call answered from the native call screen (VoIP push) joins with a token
minted for the push, which never passes through the web join response, so it
shows neither. Agents and programs joining through the SDK are
unaffected. Check that nothing is published before consent with
`chrome://webrtc-internals` or the participant list's microphone state on a
second client.

### Stopping and resuming a call's recording

While a recorded call runs, its owner can stop the recording until they resume
it: **Stop recording** in the recording pill's menu on desktop and tablet
(below the After the call ends choices, or alone when they don't apply), the
phone's **Recording** chip (for the owner a button, "Recording, recording
options", that opens a sheet with **Stop recording** and **Stop and delete
recording…**), or **Stop recording** in the desktop call **More** menu (phones
have no More menu, so the chip is their way), then confirm. Nobody else gets
the action: their pill's menu has none, and a pill with nothing to choose
is a plain status (join responses carry
`canStopRecording`, true only for the owner while the call is recorded).
`POST /call/record/{call_id}/recording/stop` (owner only; programs get 403; 404 once
the call ended; 409 for an unrecorded call; repeating it answers with the same
stop and redoes its steps) stores `calls.recording_stopped_at` and ends the
recorded stretch (the first stop stores the stretch from the call's start as
part 0 in `call_recording_parts`), so anything after is refused: a recorder
attached later is stopped, and transcript segments said outside a recorded
stretch are dropped. It answers once the stop is stored and everyone was told
(`RecordingChange::stop` in `crates/call/src/domain/service/recording.rs`),
while its egress stops and the transcription agent's LiveKit dispatch is
cancelled and the agent disconnected alongside, on a task of its own. Those
media steps retry 5 times over about 8 s; a recorder still running after that
is tried again with longer pauses for about four more minutes after the
change lets go (counted as `call.recording.runaway_recorders` by outcome, an
error when it never stops). A failed media stop never says it records again.
What was recorded is kept: each egress file lands
on its part (part 0's also on the call's own row, as for a call never stopped),
the earlier transcript stays, and the summary is written from every part's
transcript when the call ends. Everyone in the call learns it live: the room's
metadata becomes `{"recordingStopped":true}` (guests and later joiners too) and
Macro participants get the `call_recording_stopped` socket event. A stop lifts
the consent gate: an open consent notice closes, nothing is published for the
participant, and they turn on what they want without being asked. Later joiners
get `recordingEnabled: false`, `consentRequired: false` and
`recordingStopped: true`.

Stopped, everyone's pill or chip reads **Recording stopped** with a grey dot,
for as long as the recording is stopped (people who join while it is stopped
too), in the same place and frame as while recording: only its dot and text
change (the desktop pill keeps where it goes for screen readers: **Recording
stopped: Share with team**). The phone's chip sits on an opaque backing, so a
tile's border or speaking ring never shows through the owner's see-through
dark button face, and the phone stage starts below it while the call is
recorded, so it never covers a tile's volume or pin control. The owner resumes
from the pill's menu on desktop and tablet, or the phone chip's sheet
("Recording stopped, recording options": **Resume recording** and **Stop and
delete recording…**), and the desktop More menu offers
**Resume recording** (the play icon beside Stop recording's stop icon) instead
of Stop recording; the owner joining a stopped call gets `canResumeRecording`.
Everyone else's is a plain status, or a menu of the sharing choices for
whoever may change them. Resuming
asks the owner to confirm ("Resume recording?": everyone's audio and video are
recorded and transcribed again). `POST /call/record/{call_id}/recording/resume` (owner only;
programs 403; 404 once the call ended; 409 for an unrecorded call or one never
stopped; repeating it answers with the same resume and starts only what didn't
start) clears `recording_stopped_at`, starts a new part, and tells the room
first (`{"recordingStopped":false,"consentRequired":<owner asks>}`, then the
`call_recording_resumed` socket event, which carries `consent_required`). It
answers 200 then (`RecordingChange::resume`); the part's new egress and the
transcription agent start afterwards on the change's own task, which takes
seconds. Only a failed room announcement answers 500, after the resume was put
back to stopped and that was announced. An egress or agent that won't start
rolls the resume back after the answer, with the stop's own steps: the part
closes, whatever started is stopped, and the room
(`{"recordingStopped":true,"resumeFailed":true}`) and the
`call_recording_stopped` event (`resume_failed: true`) say it stopped, so every
chip reads Recording stopped and the owner's client shows "The recording
couldn't be resumed. Try again." with Resume offered again. A graceful
shutdown of the service waits for changes still running.

The owner's client (`createCallRecording` in
`apps/web/src/features/channel/Call/primitives/create-call-recording.ts`)
shows the change at once: the confirm closes on click (focus goes back to the
desktop pill or the phone chip, or to the More button when the menu opened
it), and the pill or chip flips to
what it will be with a spinner in the dot's place (`pending`, `aria-busy`,
presses ignored) until the server answers. A refused change goes back and
toasts that it couldn't stop or resume; a resume rolled back later arrives as
the room's `resumeFailed` and toasts once. What was said while it was stopped is a gap: the transcript drops it,
and the record lists `recordingParts` (each with times and its own
`recordingUrl`). Stop and resume can repeat; each holds the call's recording
until its media steps are done, after it answered. One sent meanwhile waits up
to 10 s for the hold (a stop right after a resume waits out the resume's
recorder start) and gets 409 if it is still held. The call's start-up agent
dispatch takes the same hold, never waits, and dispatches nothing once the
owner has stopped the recording. Every pill and chip reads **Recording
resumed** briefly, in the same place, then **Recording** (or, on the desktop
pill, where the recording goes).

When the owner asks people to agree, a resume asks again everyone who never
agreed in this call (including people who joined while it was stopped): their
microphone, camera and screen share go off as the announcement arrives, and the
same Join or Disconnect notice opens; Join turns back on what they had on, and
someone who agreed earlier in the call isn't asked. The recorder and agent start only after
the announcement and take seconds to join, so the remaining window is a client
that hasn't processed the room update by then (a backgrounded or throttled tab,
a dropped connection). `call_action` records `recording_consent_asked_again`.

A resumed scheduled call records each later session as the next part, the way a
resume does: the earlier sessions' recording is part 0 (or the parts it already
had), the rejoin opens a part from the new session's start, and the gap between
sessions shows as a gap. It keeps the call's recording choices: an unrecorded
call stays unrecorded, and a call whose owner stopped the recording and never
resumed it rejoins stopped, with Resume recording offered to the owner. Check
that leaving and rejoining a scheduled call before its end keeps one entry with
two parts (one per session, each downloadable), and that an instant call
rejoined is a second entry.

The record page plays a recording that was stopped and resumed one part at a
time in the same player: **Part 1**, **Part 2** … tabs under the video (their
tooltips give each part's times) switch parts, and a part that ends plays the
next. The transcript keeps one timeline across parts, with a **Recording paused
10:15–10:20** line where each gap was; choosing a transcript row or chat
timestamp in another part switches to it. The header's Download follows the
part that plays (**Download part 2**, saved as "<call> Part 2");
`GET /call/record/{id}/recording?part=N` reads any part. A part 0 whose own
row has no file yet plays the call's own recording.

The backend-free regressions are the full call host:
`CALL_FULL_HOST=true bunx playwright test --config src/features/channel/Call/discussion/browser-test/playwright.config.ts stop-recording.browser.e2e.ts resume-recording.browser.e2e.ts`
(`?recording=owner` for the owner, otherwise a participant; `stopped=true`
joins a stopped call; `recordingLatency=<ms>` is how long the server takes to
answer a stop or resume (300 ms by default; 2000 shows the pending chip);
`recordingStop=fail`, `recordingResume=fail`,
`recordingResume=rollback` (announces the resume and the stop that undoes it,
then fails), `recordingResume=late-fail` (answers the resume, then a moment
later announces the rollback, as when the recorder won't start);
`leaveLatency=<ms>` is how long Disconnect takes to leave; the
`fixture-recording-stopped` and `fixture-recording-resumed` window events are
the owner acting elsewhere; `STOP_RECORDING_SCREENSHOT_DIR` and
`RESUME_RECORDING_SCREENSHOT_DIR` save screenshots). A real stop or resume
needs a local stack with Doppler (real LiveKit) and a recording bucket.

### Deleting a call's recording

At any point in a recorded call, recording or stopped, its owner can stop the
recording and delete everything recorded so far, so nothing from before that
moment is kept or shared. `POST /call/record/{call_id}/recording/discard`
(owner only; programs get 403; 404 once the call ended; 409 for an unrecorded
call, or when another stop, discard or resume still holds the recording after
10 s; repeating it answers with the same `{callId, discardedAt, discardedBy}`
and redoes its steps) stores the stop and, in the same transaction:

- stamps `calls.recording_discarded_at` and `recording_discarded_by` (who
  asked, a user id like `created_by`; the first discard's stand until a
  resume), which archival copies onto `call_records`;
- marks the live session's `call_recording_parts` discarded (an earlier
  session of a resumed meeting keeps its recording, transcript, voices and
  summary) and clears the call's own recording columns (part 0's);
- deletes the call's `call_transcripts`;
- deletes the `voice` rows transcript ingest made from this session's speech
  (`voice.source_call_id` and `source_spoken_at`, stored when ingest inserts a
  voice). Voices are deduplicated across calls with no centroid: another call
  whose lines matched one keeps its lines without the voice (`ON DELETE SET
  NULL`) and makes a new one from its own speech, and a user's link to it goes
  (`macro_user_voice` cascades) until a call that keeps its transcript enrolls
  them again. A segment said before the discard that arrives after it is
  refused under the call's row lock, with the voice made for it.

Like a stop, it runs under the recording hold on its own task: it announces the
discard while the egress and transcription agent stop, answers once everyone
was told, then deletes every discarded part's recording file and previews from
S3. A file whose delete fails stays pending on its part
(`call_recording_parts.files_deleted_at` unset) and the stale call sweeper
deletes it within a minute; a recorder or preview that finishes after the
discard is deleted the same way, never attached or announced. Nothing else
holds the discarded audio: the summary, AI speaker names, voice enrollment and
the search document are all made from `call_record_transcripts` when the
session is archived, after the delete, and a live call is never indexed. The
`call.recording_discarded` event on `macro.calls` (`call_id`, `channel_id`,
`actor_user_id`, `discarded_at`) records who deleted it, as
`call.record_deleted` does for a record; the `call.discard_recording` span
carries the counts and `recording.discarded_by` (the user's opaque
`macro_user.id`, never their address).

Everyone learns it live: the room's metadata becomes
`{"recordingStopped":true,"recordingDiscarded":true}` and Macro participants
get the `call_recording_discarded` socket event (`call_id`, `channel_id`,
`discarded_at`, `discarded_by`); a discard never sends the plain stop
announcement. Later joiners get `recordingStopped: true` and
`recordingDiscarded: true`, and read **Not recording**. The owner may start a
new recording through the resume endpoint, recorded from then on.

#### Stop and delete in the call

The owner deletes it from where they stop it: **Stop and delete recording…**
(danger color, trash icon) in the desktop recording pill's menu, under Stop or
Resume recording, and in the phone chip's sheet (also on a native meeting's
page). The desktop More menu keeps only Stop and Resume. It always asks first:
**Stop and delete this recording?**, "Everything recorded in this call so far,
including the transcript, is deleted for everyone. This can't be undone.",
**Cancel** / **Stop and delete** (`createOwnerRecordingChanges` in
`Call/primitives/create-call-recording.ts`, traced as the
`call.recording.discard` interaction). Nobody else gets the action. As with a
stop, the confirm closes at once and the owner's pill or chip reads
**Recording deleted** with a spinner until the server answers; a refused
delete goes back with "The recording couldn't be deleted. Try again.".

Every pill and chip then reads **Recording deleted** for a moment and **Not
recording** with a grey dot after (`createRecordingNotice`); someone who joins
later reads Not recording. The owner's pill menu offers only **Start
recording**, and the phone chip, with that one change to make, asks for it at
once ("Not recording, start recording"); either confirms **Start recording?**,
and every pill reads **Recording started** for a moment.

The record page says who deleted it: a **Recording deleted** row with their
name and time in Details, and, when nothing was recorded after, the transcript
reads "Recording deleted by <name>. Everything recorded and transcribed before
then is gone."

The backend-free regression is the full call host:
`CALL_FULL_HOST=true bunx playwright test --config src/features/channel/Call/discussion/browser-test/playwright.config.ts delete-recording.browser.e2e.ts`
(`recordingDiscard=fail` refuses the delete, `stopped=discarded` joins after
one, the `fixture-recording-discarded` window event is the owner deleting it
elsewhere, and `DELETE_RECORDING_SCREENSHOT_DIR` saves screenshots).

### Programs in calls

An agent account joins with its own API key through the SDK. Starting a channel
call uses `POST /call/{channel_id}`; joining an existing call uses
`POST /call/record/{call_id}/join`, which never starts one. Meeting joins use
`POST /call/meetings/join/{token}`. When only programs have remained in a call
for 60 seconds, the call ends automatically.

### Pinning call tiles on desktop

Hover or keyboard-focus a participant, your own view, or a shared screen to reveal Pin. Clicking the tile also pins it. The pinned tile takes the stage, with everyone else, including your own view, and active shares in the strip. A share normally occupies the stage when nobody is pinned. Hover the pinned tile for Unpin, or click it again. Switching directly to another tile replaces the pin. Pinning uses Speaker placement unless Sidebar is selected and never changes the saved Layout choice. If the pinned person leaves or the shared screen ends, the pin clears and does not return on reconnection. Pin actions record `call.pin` interactions. On phones, hold a tile for the anchored Pin/Unpin menu; plain taps do not pin. The selected tile lifts above a dimmed stage. A pinned person fills the top, with everyone else including you in one row below. The Unpin pill stays visible on phones. Moving the touch cancels the hold; Escape or touching outside dismisses the menu.

On supported desktop browsers, hover or focus a remote person's tile for Volume,
beside Pin. The same control is available in the call roster and floating player.
The slider changes only that person's microphone playback for you, from 0–100%.
Drag up to increase volume, click the track to jump, or use the wheel and arrow
keys for one-percent steps. The narrow popover has no visible heading.
The small avatar above the slider is the viewer; its tooltip and
the slider label explain that only this device changes. The thumb uses the
shared white switch appearance. It survives track resubscription and leaving the call view, but resets
in the next call. Your own tile, agents, phones and native mobile apps do not show
it; screen-share audio is unchanged. Only an explicit 0% choice marks a person as
muted for you; an unset SDK gain never does. At 0%, the speaker control and that person's
tile/avatar show a muted-speaker badge labelled **Muted for you**, distinct from
their microphone status. Their own muted microphone keeps a crossed-out microphone
with a **Microphone off** tooltip. When both states apply, both indicators remain
visible on tiles, avatars and in the player and roster. Raising volume clears only
the personal-mute badge across call views.

### Browser call diagnostics

Browser OpenTelemetry requires `enable-browser-otel` (or
`VITE_ENABLE_BROWSER_OTEL=true`) and a configured exporter. PostHog deliberately
drops events on private call-link routes; it is not a substitute for these traces.
Existing `call_action`, audio-processing, and receiver-health analytics describe
other parts of the call, not waiting-room permission outcomes.

Find `meeting.join` by `call.id`, then use its `meeting.setup.id` to find that
page's earlier `call.media.capture` spans, including guest attempts. The setup ID
is random and scoped to the page owner; it is not derived from the share token.
Each capture records the device, whether it was enabled, the trigger, outcome,
and whether the captured stream was retained. Camera permission can succeed
while its toggle remains off. A pending request cancelled by navigation ends
with `cancelled`; a camera constraint fallback emits `call.media.constraints_retry`.
Join records final `meeting.join.microphone_access` / `camera_access`, enabled
flags, and whether each live preview track was handed to the call.

Failures include an allowlisted `error.type`: `NotAllowedError` or `SecurityError`
indicates blocked access (browser, OS, or policy), not proof the user explicitly
clicked Deny. `NotFoundError`, `NotReadableError`, and `OverconstrainedError`
help distinguish missing devices, capture failures, and unsupported constraints.
Unknown provider errors are redacted. Raw error messages, device labels/IDs,
guest names, and bearer URLs/tokens are not attributes.

`call.connect` and background `call.media.setup` are children of the join flow.
`call.media.publish_prejoin`, `enable`, and `toggle` expose publishing/capture
failures after admission; `enumerate` and `background` cover waiting-room
device lists and effects. `call.media.screen_share` records which picker ran
(`native` or `browser`), Screen Recording access, the source count and kind,
and whether the user cancelled; failures add the underlying
`call.media.screen_share.error_type`. A completed join/setup does not imply every device
worked: inspect its media children. Later toggles and connection-state samples
are searchable by `call.id`. `call.connection.disconnected` records the SDK's
numeric reason when available. These spans cover the browser LiveKit path,
not the native CallKit media implementation.

Verify allowing and blocking each device, joining with both off, granting
access on retry, and leaving while a prompt is pending. Confirm setup and join
share the setup ID and that media failures remain visible when join succeeds.

### Sharing a call

With quick calls enabled, channel calls use the same **Copy Meeting Url** button
as instant and scheduled calls. Clicking it creates the share link and copies it;
opening the call tab alone does not create a link. If loading fails, click again
to retry. If clipboard access fails, a selectable URL appears below the button.

A channel call's **Share** dialog has a `Team access` control (None or View) for the
same canonical team share. Saved-call Details keeps an always-visible **Share
with team** card below metadata.
While a call is live, the recording pill at the start of the controls bar (the
bottom island's sharing control on phones) instead opens **After the call ends** with
**Share with team** and **Share with channel** options, or **Keep private** for
calls without a channel thread. Each option explains the resulting access under
its name; choosing the current option does not save again. Controls
are disabled while connecting or saving. Team sharing is canonical **view** access
(the same `Team access` model documents and AI chats use). Calls in DMs and private
channels start unshared (**Share with channel**, or **Keep private** without a
channel thread); calls in team and public channels start with **Share with team**.
Any participant with edit access can change it, and other
participants see it update live. When the call ends, **Share with team** lets the
creator's team open the recorded call, read the transcript and AI summary, and find
it under Calls and in search; **Share with channel** and **Keep private** grant no
automatic team access.
Afterwards only the call's **creator** can change it; everyone else sees the
current sharing state and an explanation naming the starter, without a switch.
Team sharing is independent of channel access and of link sharing.

Standalone instant and scheduled calls are excluded from team memory. They have no
team-sharing or `Team access` controls during the call or on the saved recording.
Signed-in participants keep direct access to their recordings, transcripts, and summaries;
joining a standalone call never makes its content available to the wider team.

### Android native channel calls

Android channel calls use a native call activity rather than browser media.
After joining, the themed drawer shows a large participant tile and a horizontally
scrolling participant strip without the transcription agent; tap a strip tile to make it primary. Speaker toggles
speaker mode (hold it for headset/Bluetooth routing), Mute and Video control capture, and **Leave** ends the call.
The local primary video tile exposes Switch camera. Swipe the drawer handle down,
tap outside the drawer, or use Back to shrink it to a thumbnail over Macro, as on
iOS: tap it to reopen the drawer, drag it to another corner, or drag it past a side
to tuck it away (an edge tab brings it back once someone else is in the call). Leaving the app continues the call in system PiP (you and the
active speaker); tapping PiP shows Android's menu with Mute, **Leave** and expand,
which reopens the drawer. **Open call controls** in the web call controls also
reopens the drawer. Leaving the channel does not end the call. While ringing,
a locked phone opens a full-screen incoming-call screen when permitted, with
caller initials/name, channel context and large Answer/Decline controls. Back
hides this screen and leaves the call available in its notification. Incoming calls
also expose Answer/Decline in the **Calls** notification channel, including while
locked/backgrounded. When full-screen access is unavailable, the notification
remains usable; Answer opens the call screen directly for microphone permission
and retry errors. Verify allowed/denied full-screen access, missing microphone
permission, cancellation/expiry and stale notification actions after a replacement
call arrives. While Android 14+ blocks full-screen notifications, a toast
offers **Allow** (system setting) or **Not now**; returning to Macro with access
granted removes it. PiP is a native, device-dependent
flow. Browser-only tests cannot validate Telecom, FCM wakeup or background media;
follow the hardware matrix in [Android development](../development/android.md#native-calling).

Synthetic emulator captures: [incoming screen](media/calls/android-incoming-call.png),
[notification fallback](media/calls/android-call-notification.png), and
[microphone permission after Answer](media/calls/android-call-microphone-permission.png).

### Microphone permission in the mobile apps

Calls ask for the microphone when the user starts, joins or answers one, before
the join request: Android through `prepare_join` and the call screen's Answer,
iOS through `request_microphone_permission`. iOS shows its prompt once and
Android stops showing it after repeated denials, so a denial points to Settings:

- Android native calls can't connect without the microphone. A denied join
  says so instead of blaming the connection and shows a **Microphone access is
  off** toast with **Open Settings**; the call screen shows **Open settings**
  after a denied Answer or camera request.
- iOS native calls join muted. Whenever the call tries to unmute (on connect,
  from the drawer, or from CallKit), the native session shows a **Microphone
  access is off** alert with **Open Settings**.
- Calls in the browser engine (meeting links outside the iOS app's native
  meetings, and builds without native calls) join muted; the join and each failed unmute show the same toast, with **Open
  Settings** only in the iOS and Android apps.

Verify by denying the prompt, then joining again after access is off in
Settings. `call.microphone_permission.request` and
`call.microphone_access.open_settings` spans record the outcomes.

Native Android call spans use service `android-calls` and the opaque `call.id`.
The existing telemetry gate also controls cold calls. W3C context connects the
push producer, notification/activity, permission and answer phases, and status
HTTP requests; connection and cancellation outcomes end the incoming trace.
For local collector verification and the exporter fixture, see
[native call tracing](../development/android.md#native-call-tracing).

### Calling an agent teammate

An agent teammate (`enable-agent-teammates`) joins calls from its own computer
and speaks with the voice in its repository's `config/voice.json`: the one
picked when it was invited, or set later from **Team → Members** (see
[agent teammates](settings.md#agent-teammates)). A changed voice applies from
the agent's next call. Its speech runs through Macro's speech gateway on the
agent harness service (`/brain/inference/stt` and `/brain/inference/tts`, the
agent's own key), so call audio and synthesized text are billed as the agent's
AI usage.

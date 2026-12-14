# Pull requests

## Pull requests — `/app/reviews/pr/<foreignEntityId>`

Opening **Reviews** from the mobile dock or its **More** drawer starts on **Pull
requests** (the **All** scope). Explicit review-tab links keep their selected
scope; desktop's default scope remains **Involves me**.

The sidebar **Labels** section lists GitHub labels, not Macro tags. Keep this
section separate from Macro tag lists. GitHub labels are also available in
**Filter pull requests → Label** on desktop and **Open pull request filters →
Label** on phones.

Every pull request item opens this view once Macro has synced the pull
request and the viewer can read it, through one shared opener
(`usePullRequestOpener`): PR mentions (in messages, documents and agent
replies), a PR shared on a channel message, agent PR cards and Magic Chip PR
rows, an agent session's header chip, the PR on agent session rows (Home,
the Agents sidebar and the phone list), the Changes pane's **View pull
request #N** and **Pull request #N**, and a Cursor notification's `#N` chip.
It opens beside the conversation on desktop (a new split, or the pane that
already shows that PR; session rows open in place unless Shift is held), in
place on a phone. A PR Macro has not synced, or the viewer cannot read, opens
on GitHub. A click never waits on the network: before the lookup settles, an
item with a Macro id opens its PR view and a bare GitHub link opens GitHub.
Mentions and chips look the PR up when shown, session rows and notification
chips on hover or focus, and a click starts any lookup still missing. None
is a GitHub link (chips and rows are buttons; an editor mention is a mention
chip), and each opens through the split router as other Macro items do: in its
split or the active one, Shift beside (Shift+Option below), Cmd (Ctrl
elsewhere) a new desktop tab where tabs are on. Middle-click and the browser's
link menu do nothing on them. While the viewer's GitHub account is not linked, a mention is
a plain GitHub link. Explicit **Open on GitHub** actions (hover cards, menus,
an agent header chip before the PR syncs) are real GitHub links.

Macro-linked GitHub pull requests open inside the Reviews shell. In Home's
preview, PR title/actions contribute to the existing PreviewFrame header;
no second top bar is added, and responsive widths use the preview pane. The docked app
sidebar keeps its normal collapse and expand behavior. The PR page has text-only
**Overview** and **Changes** tabs, with GitHub addition/deletion totals on Changes
when space allows and no Overview count. Phone Changes never truncates its label:
intrinsic CSS wrapping clips the entire counts accessory when space runs out,
while its totals remain in the accessible name. Width and text-size changes
reflow automatically; desktop band/slim-bar totals stay unchanged. Switching
tabs replaces the content in the same pane; it does not open a nested split.
Old `/app/pr/<foreignEntityId>` links still redirect into Reviews, and copied
links use `/app/reviews/pr/<foreignEntityId>`.

A cold load shows one skeleton (`PrViewSkeleton`) built from the page's own
loading pieces in the page's geometry: header, tab bar, Overview and, on wide
desktop panes, Details. The Overview/Changes tabs stay an inert placeholder with
the real tabs' footprint until the PR record arrives, so no control appears
ahead of its content and nothing moves when the page fills in. The load is the
`pr.page.view` flow; its phases include `pr.detail`, `pr.merge_options`,
`pr.mergeability`, `pr.linked-sessions` and `pr.references`.

## Header and Details

The lifecycle icon shows open, draft, merged, or closed and never shrinks beside
truncated top-bar text. Known open-PR conflicts, check failures, and requested changes tint the page without
replacing the lifecycle icon. CSS owns the tint: the scroller's `data-pr-status`
selects open, merged, draft, changes-requested, checks-failing, or closed;
the nearest `data-theme-light` boundary supplies the light/dark peak, including
nested gallery themes. Desktop uses a 450px bright-top-edge B page gradient;
phone uses D's radial glow, 102.56% across by 450px. Both start at the scrolling
content's top. A 200px extension above the page image paints negative overscroll.
Pinned strips/tabs freeze a CSS image at the measured title/pill activation slice,
not live scrollTop. The sticky diff toolbar instead uses a plain solid page-depth
surface when shared sticky displacement detects that it left its natural position.
All shapes mix semantic tokens in oklab and interpolate in oklch. Draft uses
muted ink. The main title wraps; the top-bar title and breadcrumbs truncate
on one line. Its checks icon summarizes stored check runs; activating it opens a
C1 checks-only dialog, 640px wide and fixed at the smaller of 720px or viewport
minus 160px for every filter. Header and All/Failing/Running/Passed tabs never move;
every tab uses one level of collapsible job groups, with all groups initially open.
Checks group by the prefix before the first ` / `; grouped rows show only the suffix.
A job spanning states stays together in All; filters limit its visible checks before
grouping. Order jobs by failed, then running, then completed work, preserving GitHub
order within each priority; order rows the same way. Checks without a job prefix
share one final Other group with full names. Job headers reuse the Details section
component: name, adjacent caret and its small count, without a state icon. Details'
checks list stays flat. Every filter shows one centered muted empty line when empty,
including No checks in All; the title icon also opens an empty PR's overlay.
Neutral/skipped runs never count as passes. Filter-tab running icons stay static;
active check rows use the app's warning/pending gold Spinner and quiet current-color track.
Skipped markers keep the original muted neutral color. Available durations and GitHub
run links appear; durations at least 24 hours use days/hours. Queued/waiting
runs have no elapsed clock, and terminal conclusions/completion timestamps stop
clocks even when a stored status is unfinished. GitHub fetches checks for the
head SHA; sparse refreshes never preserve old checks across known head changes.
Workflow names stay omitted because stored runs lack them.
Phones use native half/full MobileDrawer snap points: checks starts near half
height and drags to full height. FixedContent fitSnapPoint keeps the scrolling
list inside the visible snap area, below equal-width tabs, group cards and
44px rows. Empty filters, including zero-check PRs, use the same single-line states.

The pills show the author, opened date when known, a GitHub link, branch names,
linked tasks, and GitHub labels. The GitHub link retains its number and external
link icon at narrow widths. When the base is the default branch, clicking the
head-only branch pill copies its name and shows the standard copied feedback.
For non-default bases, the pill opens the full head and base names with separate
copy actions. All header-pill icons use equal end and vertical insets.
Header pills use the accepted semantic control frame at Layer depth 2: 28px on
desktop with 16px icons/avatars, and 36px on touch with 20px icons/avatars. Icon
insets are concentric, text ends have 12px/14px breathing room, and internal gaps
are 6px. Main values use ink, secondary values muted ink, and feedback uses overlays.
Only a copy-only branch pill shows a copy icon; popover branches copy inside their
popover. Phone branch sheets use touch-height whole-row copy actions with
labels, mono names and CopyFeedback, shared drawer groups and 16px gaps.
Touch pills keep the same frame rather than a translucent fill.
GitHub labels keep the standard label-pill styling at the same 28px desktop/36px
touch height and text size as the other header pills, preserving their own dot
layout and padding. Compare states in the
[PR component gallery](/app/debug/ui?ui=pr-page).
Optional backend data stays hidden until available; missing dates or reviewers
are never guessed.

At 1224px of PR-pane width, Overview can dock **Details** on the right. The
header toggle remembers whether the column is shown without moving the text's
left edge. Below that width, and always on Changes, the toggle opens the floating
Details popover anchored below its toggle instead of at the window edge.
Escape or the toggle closes it. Docked and floating Details reuse the app's
side-panel enter/exit motion only for user toggles, including docked keyboard
toggles, with reduced-motion support. Tab or docking-mode switches show/hide it
instantly. Dock space remains reserved through a toggle exit so content does not jump.
The transient floating state remains independent of the remembered docked choice. On phones, the Info island
opens Details in a drawer. The drawer reuses the same checks, reviewer, stack,
label, and linked-work lists with touch-size rows. Missing sections stay hidden.
Desktop and phone Details retain linked agent sessions: open accessible sessions,
link another session, and unlink user-created associations. A compact empty state
uses a title, short supporting line, and standard-size secondary Link session action, following
the saved-views pattern. Populated sections put the add icon in the header.
Private/deleted sessions remain non-openable, agent-created associations remain
protected, and loading/errors retain retry behavior.
Desktop Details (docked and floating) and the phone Details drawer end with
**References**: the channel messages that shared this pull request, with their
count, using the same References rows as documents, emails, calls and agent
sessions. Like theirs, the section stays hidden while loading, on error and when
nothing references the PR. Opening a reference from the phone drawer closes it.
`@`-mentions of a PR are not recorded as references, so they do not appear.
Every desktop Details section uses the same header component, insets, weight,
size, and 20px section gaps. Checks has no summary in Details; the state-count
tooltip stays on the title checks icon and a small ring remains in the checks-only
sheet. Stack shows x/n, Labels has no count,
and Files keeps +/- totals. Stack rows share balanced horizontal/vertical padding; selection adds
background only. Clicking opens the PR in the app, with Shift-click opening a new
split. Stack rows use the record IDs in the stored Soup snapshot, with an
already-cached identity fallback for provider-only rows, never a by-source service
lookup or row preloading. Unsynced records become available through Soup updates.
Phone Details uses MobileDrawer labels/sections, 16px group gaps and a roomy
handle, without hairlines. It contains only the guarded, state-appropriate primary
Merge, Ready for review, or Reopen control; blocked Merge stays disabled, while
merged and unavailable controls stay hidden. Convert to draft and Close remain in
the title drawer, not Details. View all checks transitions the same Details drawer
to checks, with Back to Details instead of stacking a second drawer.
Reviewer sections use Trial D: observed approved/total progress, compact or touch
rows, and a state icon immediately after each truncated name. Rows sort by changes
requested, approved, commented, requested, and dismissed, then by name. The icon's
state appears in the standard bottom tooltip on hover or keyboard focus and in the row's
accessible label; no separate state label or action occupies the row's end.
Pending-first checks
show at most five rows; **View all checks** opens the dialog. Rows keep their text
inset inside rounded hover shapes.

Above 1440px of PR-pane width, the header and content use a centered 1376px
container. Sections group through spacing, typography and surfaces, without
structural borders under the band, between Details sections or columns, above
Discussion, or around comment diff excerpts. Controls, pills, the app panel edge,
overlays, and floating review islands retain their outlines. The normal top bar
stays untinted. The scrolling page tint spans both columns and reaches the content
through transparent layout wrappers; the frame and real nested file/Card surfaces
keep their own opaque fills.
All breakpoints use the PR pane, not the browser window.
Desktop band spacing scales with the PR container: title padding is pt-5 below 720px, then pt-6/7/8 at 720/1224/1441. Below-tab flow space increases from h-0 to h-1/2/3 at those same widths, outside the measured 48px sticky row. Activation still measures the real title/pills; the gradient remains 450px and phone spacing is unchanged.

Page, Details, tree, picker, and checks scrollports use shared ScrollArea parts over
the existing CustomScrollbar. Native Viewport owns refs, events, sticky children,
and drawer scrolling semantics; desktop gets the app overlay scrollbar and phone
retains visible native scrolling. Checks content includes bottom padding inside
the scrollport, below the fixed title/tabs and above the frame edge.

## Overview

Overview shows the GitHub Markdown description, then collapsible **Discussion**
and the merge box. Long bodies collapse behind **Show more**. Description,
comment and review images use the shared Markdown image handling: natural size
capped at the content width, or the author's `<img width/height>`, opening the
image viewer on click. Images in Markdown or HTML table cells, mid-sentence, or
inside a link show in place, capped at the cell or line width; clicking a linked
image follows its link. GitHub attachments (`github.com/user-attachments/assets/…`)
and files of the pull request's repository that a body links to
(`github.com/{owner}/{repo}/raw|blob/{ref}/…`, `raw.githubusercontent.com/…`)
load through `GET /github_pull_requests/{id}/image?url=` with the viewer's
GitHub App access, so private repositories' images show in the browser; other
images, and these in the desktop and mobile apps (whose webview lacks the
session cookie), use the image proxy. An image the route cannot serve (no App
access, another repository's file, SVG) retries through the proxy, and an image
that still fails to load shows as its link. **Hide
bots** removes bot comments while preserving human replies. If that empties
Discussion, the plural hidden-bot count and **Show** action appear; **Show**
disables Hide bots. A genuinely empty feed shows **No comments yet**.
Desktop description/discussion authors match channel messages: text-sm/font-medium and the shared 32px --user-icon-width avatar token. Phone identity sizing remains unchanged.
A human reply from
a bot-rooted thread shows a reply arrow, 16px avatar, bot name, and truncated
root excerpt on one line. Clicking reveals an indented root quote above the reply;
clicking again collapses it, without extra nesting lines. Submitted reviews with
bodies render full cards; bodyless decisions use compact author/state/time events.
Inline threads nest under retained reviews, while empty commented wrappers disappear
and leave standalone threads in their existing submission order. Reply chains and
GitHub source-ID namespaces remain distinct. PR-specific anchor matching uses the captured patch's current line,
then original line, and respects a known diff side. An unknown side with matches
in different hunks is ambiguous and gets no excerpt. Shared captured-diff-excerpt
crops and rebases one hunk; DiffExcerpt renders it without a new patch request.
Missing captured context retains a file anchor without a code window. A thread's
file:line link is a separate first line in the body, after the header and
before code windows or comment text. Other comment rows keep their reference
pill below metadata. Suggested-change fences render as display-only blocks.
Review comments with no current line but a retained originalLine show a small
**Outdated** badge with violet ink and a same-hue inset ring, distinct from running
checks' gold. Thread headers stay on one line: avatar, name, timestamp next to the
name, then the Outdated badge when applicable. Headers are not disclosure controls;
there is no caret or reply count.
All review threads, including outdated threads, show their full comment bodies and
replies. There are no collapsed previews, Show/Hide actions or per-thread disclosure
choices. Outdatedness does not imply resolution.

The M2 merge box uses the standard raised Card slots without an outline or
internal divider lines, retaining the canonical ambient shadow. Its main
surface sits two Layer depths above the page (depth 3), and its checks use
bg-inset at that same depth, with 6px outer gutters and radius, not another raised Layer.
It keeps one headline, available conflicting paths,
up to four checks ordered failing/running/passed, and Merge when ready on the
left of the available Merge buttons in the footer. Native stack consent uses the
shared confirmation dialog with roomy 24px slots, a borderless footer, and the
short Update stack action. When all checks finish without failures, one **All checks passed**
summary row replaces the list and opens the full checks dialog, including when
runs are skipped or neutral. Failed or unfinished checks retain the list;
zero checks has no section. C1 still distinguishes neutral/skipped runs from real passes.
Headline priority is draft, conflicts, failed checks, requested changes, pending
reviews, running checks, then ready. An unassociated viewer gets the author layout;
identity-backed reviewer actions never guess who the viewer is. Unknown mergeability
and zero checks do not block an otherwise eligible merge; unknown branch status
gets no positive No conflicts chip. Approval requirements and conflicting paths
remain hidden when absent, rather than inferred from other data.

Header actions navigate to Changes or follow available GitHub run/review/conflict
links. Every check row links to its known check URL in a new tab, without a
separate trailing link control; an arrow-up-right sits directly after each linked check name in a reserved slot. It appears on hover or keyboard focus without moving the name or duration. Rerun buttons stay outside the link. Missing-URL
rows stay noninteractive, and failed checks have no special row background.
View all checks opens C1 from a shared Button row with the system caret-right;
the successful summary keeps the same geometry and its success icon.
The lead icon/avatar aligns to the heading's first line while action pills center
against the text. The phone uses the same M2 component and tokens, in normal
Overview flow, full-width and square to the viewport edges rather than floating
above the dock. Its Card owns the internal bottom safe-area/chrome inset. Short
Overview content attaches M2 to the visible bottom; long content scrolls normally.
Merge uses the existing success Button when eligible, or secondary with the app's
normal disabled treatment.
The page's menu and Merge buttons share readiness. Confirmation rechecks requirements,
PR identity, and account before allowing the existing merge operation. Existing
merge, draft, close, and reopen actions keep GitHub's permission and branch-protection
checks; refusals retain the existing feedback.

**Ask Macro**, sharing, and the title menu retain their existing app actions.
The standard header action outlet, shared Share action, and shared
right-panel toggle sit at the top bar's right end with normal app spacing.
Phone title menus also include Ask Macro and existing lifecycle actions.
PRs remain separate from Tasks and cannot be favorited.

## Changes

Changes displays the captured patch through the shared diff renderer. The file
tree docks on the right from 1162px of PR content-container width; below that the tree
opens in a popover. Search and filters belong to its header. Selecting a file
reveals that file in the diff. Hiding the tree gives its width back to the diff.
This PR-specific composition does not change the agent-session Changes pane.

One page scroller serves Overview and Changes over an opaque panel frame. One
absolute gradient layer starts at its scrolling content's top and spans the full
pane, beyond the max-width container and across both desktop columns. It scrolls
naturally with the page, never the viewport. Desktop B and phone D use a fixed
`--pr-tint-length:450px`, independent of title wrapping. CSS selects the tint by
status and nearest theme boundary. A 200px extension above the page layer paints
overscroll without changing the scrolling gradient's origin. Transparent header,
body, Details and Changes wrappers expose the tail behind the start of the content;
real merge/file Cards and pills retain their own fill. No fixed attachment,
filters, or scroll-driven style writes control this image.
Page content remains panel Layer depth 1. Each file has one rounded, borderless container
two Layer depths above the page, with spacing between files; its header and diff
share that depth's solid surface. The sticky header stays inside the file
container. The title band scrolls naturally;
the top bar stays visible and tabs pin.
The diff toolbar, file headers, and docked tree stick to that same page
scroller, not an inner diff scroller. On desktop and wide touch, Unified/Split stays directly visible at
720px and above; below 720px the layout is Unified only. Phone diffs stay unified and omit both the mode control and its label. At 400px and below,
More keeps only grouped collapse/expand-all and refresh actions, not layout choices. At every width, file cards reach both
edges of their available container, while toolbar gutters remain. Each file header
shows its name before its directory, status, addition/deletion totals, copy-path
action, and stored review-comment count. Clicking non-interactive header space
expands or collapses the file; buttons, checkboxes, and links keep their own actions. Folder rows use
one leading icon and a whole-row toggle, with a passive trailing caret showing
expanded or collapsed state, never a second disclosure button. The passive
caret reserves its space and appears on row hover or keyboard focus-visible,
remaining visible on touch.
Loading uses the same filled file Cards, 48px header rows, gutters, spacing and
radii as loaded diffs. App ListSkeleton parts preview icon/name/count header
slots and varied diff lines on desktop, phone and unloaded swipe destinations.
Sticky file headers retain their file container's own solid surface. The tree
header stays transparent. The toolbar is transparent at rest and takes only the
page Layer's plain solid surface when shared sticky displacement measures it
past its normal-flow marker at the computed sticky inset in its real scrollport.
The PR passes explicit scroller, marker, and resize-target refs, not DOM queries
for feature selectors or the slim-strip threshold. It never uses a status gradient.
Changes does not add a back button.
New captures expand files with at most 40 changed lines; explicit collapse
choices for that capture take precedence.
A file whose capture explicitly marks patchOmitted shows the translated Diff too large to show notice inside its card, with Open on GitHub when a destination exists. A truncated capture with every file explicitly text-omitted, or an empty capture with an explicit global truncation flag, replaces the list with the same notice and omits file-jump controls. Mixed binary/text captures keep their file cards, and patch errors retain Retry before any omission notice. Partial captures keep their available file diffs. Byte counts and an unloaded/missing patch alone never imply this state; binary, rename-only, loading and request failures keep their distinct behavior. Server-provided not-ready explanations remain visible without guessing a size classification. File links use captured head SHA, or base SHA for deleted files, and fall back only to a known PR URL.

The top bar does not auto-hide in either tab. After the measured title and pills
scroll out (typically about 86px), desktop's band tab row becomes Slim bar D:
**Overview** and **Changes** with addition/deletion totals at the left, followed
by a tooltip-named icon-only **Scroll to top** button. The right end shows Merge
for an open PR, green when enabled and gray/disabled while blocked. Draft PRs
show **Ready for review**, and closed PRs show **Reopen**, only when their action
is available. Merged PRs have no right-end action. The strip has no lifecycle
icon, PR number, title, checks trigger, or stack pill.

The row remains 48px tall on its opaque CSS-owned status tint, without a bottom divider. Pinned desktop and phone slices freeze at the measured activation threshold, not scrollTop; the page image remains in the native scroller.
It switches instantly without moving, resizing or dimming its controls. Scroll
to top targets the same page scroller smoothly, or instantly with reduced motion.
Details and the file tree start below the strip. Under the persistent top bar,
the strip sticks at 0px, the Changes toolbar/tree header at 48px, and file headers
at 96px. The same strip applies at 900px. In minimum-width panes, the left
cluster can scroll horizontally rather than shrink or lose counts, keeping the
right action fixed. At 400px the toolbar menu rules still
apply. Phones retain their islands and pinned touch tabs without a desktop
strip. The opaque phone frame reaches the screen's top edge. Its shared header
reserves measured safe-area/header clearance before the title, above host scrims
and below floating chrome. The single page glow starts at the screen edge and
scrolls with the content, not the header height. Pinned tabs freeze the page's
activation slice, including the existing safe-area cover without counting its
inset twice. The frame adds no duplicate glow. The sticky Changes toolbar uses
plain page-depth surface; file headers keep their own solid file surfaces.
Collection details register their own measured scoped header, while Home previews retain their existing scope. Only
the content body resets the consumed top inset; both tabs, including
loading/error states, retain their measured bottom chrome clearance. Drawers
keep their existing safe-area bounds. A standard Back control
returns directly to the owning list, Details is circular, and title, pills, tabs,
Overview, Changes toolbar and file containers use --mobile-chrome-gutter, matching
the header islands rather than desktop's title-text inset. An empty accessory contribution suppresses the floating New action.
Phone tabs replace route search without adding Back steps; desktop and agent
sessions retain their existing history. Home forwards its explicit list-return
callback; Reviews supplies its parent-owned CollectionPanes return-to-list action.
The standard Back control uses that owning-list action even without a page
callback or split history, preserving the parent's Reviews scope. The phone's
Reviews list return replaces its detail entry so later Back does not reopen the
PR; ordinary desktop breadcrumb navigation keeps its existing history policy.
Phone checks job headers reuse the same collapsible Details section pattern as desktop with a 44px touch target; check rows retain 44px touch sizing.
Phone swipes use the app Pager with 24px system-edge clearance and native axis
locking. Shared admission rejects nested horizontal scrollports, editable controls,
sheets, and the interactive diff excerpt's `data-pager-swipe-ignore` surface;
the PR adds only phone and sheet gating. Phone tab taps animate the pager; taps and
gestures share the traced selection path without adding Back steps. Non-phone
touch selection stays instant, and leaving phone mode cancels pending motion.
One native scroller keeps shared header collapse and each tab's independent
content depth, so switching does not jump the band. Inactive pages remain
rendered for motion but are inert and hidden from assistive technology. Reduced
motion skips settling animation. The phone diff content retains bottom clearance.
The GitHub pill uses the filled-circle mark. Shared Button and Tabs indicators
appear on keyboard focus only and retain outlines in forced-colors mode.

The PR phone view alone opts into shared scroll-intent dock hiding. Real downward
scrolling hides the dock after a small threshold; upward scrolling reveals it.
Restores and file jumps suppress dock intent. Top, leaving the view, sheets,
keyboard and dock focus restore it. The hidden dock is inert, its reserved inset
stays stable, and the accessory island moves into its space without changing
header islands or pinned tabs.

The review island appears only on Changes when files exist. Its position trigger
starts with the system File icon and includes a translated accessible position/total
label. The desktop picker reuses the standard popover search row; the phone Files
sheet uses tall filled PickerSheet search. Phone omits diff mode and the toolbar's
tree control, leaving file selection in that sheet. The accessory island's More
menu contains Collapse all/Expand all and Refresh, never Unified/Split. One Previous/
Next pair traverses all files, disabled at the ends. When viewed state and its
write exist, that same pair skips viewed files, and progress/Unviewed filtering
return. Finish review/Review remains gated on submission availability.
Without an active selection, all-file position defaults to file one and Next
opens file two. Unviewed navigation includes the first unviewed file until an
active selection exists.
Phone FloatRegion and drawers stay parent-owned; file jumps go through the shared
pager/dock owner so they preserve navigation history and suppress scroll intent.

## Unavailable review capabilities

Timeline pushes, re-running checks, commenting, replying, pending review
comments, submitting reviews, resolving threads, committing suggestions,
viewed-file state, commit statuses, required checks, and linking tasks from
this page require additional backend support. Their typed
sources return no data and their actions are hidden or unavailable; the page
does not claim to persist local substitutes.

Synthetic states exist only as fixtures in the isolated PR component gallery
and tests. The routed PR page always uses live stored data and existing actions;
URL parameters and session storage cannot switch it to sample data.

Browser and touch verification use the running preview. Check tab alignment,
sidebar-open and collapsed widths, a second split, Details docking and Escape,
branch copying, check links, hide-bots behavior, whole-page scrolling and sticky
controls, narrow diff controls, phone safe areas, and drawer focus restoration.
A failed first load
shows a local Retry control without blanking unrelated app chrome.
Description and comment screenshots hosted on GitHub (including
`blob/…?raw=true` links) render in the body, in the browser and the desktop
app; private-repository attachments and linked repository files render in the
browser and show as their link in the desktop and mobile apps. An image that cannot load shows as its
link, never "This image could not be found."

The PR page and Reviews list read the same normalized GraphQL Soup records.
The page uses an exact internal-record-ID Soup query, so subscription updates
reach its title, checks, timeline, and status without a separate REST record cache.
The `github_pull_request_updated` gateway message updates mention/chip caches
and calls `recordExternalWrite` to fence older in-flight Soup responses,
including empty flat or grouped pages. The shared exchange owns recovery; the
client never overlays or optimistically writes PR metadata.
Mention/chip freshness is compared per stored record, so a newer personal copy
does not suppress an update to a team copy of the same GitHub pull request.

Reviews list search runs on the server: 150 ms after typing pauses, the list's
Soup query is sent again with a `search` literal in `githubPullRequestFilter`,
matching title, `owner/repo`, number, or author login case-insensitively within
the active scope and filters. A search no pull request matches shows the empty
state after one Soup request, not after paging through every pull request.
The updated sorts order pull requests by when Macro last stored their record, not
by GitHub's update time, so connecting an installation, which re-stores every
open pull request, moves those to the top of "Recently updated".

PR actions remain REST calls. Buttons and cards stay pending while a call runs
and show errors on failure. A successful merge, close, or draft change does not
move a board card or rewrite page metadata: the resulting state arrives through
`soupUpdates`. Live GitHub mergeability and merge options remain separate
TanStack queries, cancelled and revalidated after an action. Inactive live
queries become stale without refetching. No client PR-record refetch loop remains.
Auto-merge enabled/disabled deliveries use the same PR update path. The PR-page
integration reads repository merge options and native auto-merge/queue state as a
separate viewer-authenticated snapshot, never a Macro preference or a new poll.
Its action layer enables/disables GitHub auto-merge, or enqueues/dequeues when the
base branch reports a merge queue. The redesign's adapter owns those controls;
the legacy detail does not gain a second merge settings UI.
The same push refreshes the linked PR title and additions/deletions in an agent
session's Changes header, across mounted captures of that PR only. Those statistics
have no timer: a 30-second stale time, window focus, and connection recovery cover
missed updates. Existing mergeability and agent-review polling are unchanged.

Reviews items include the latest review per reviewer, the aggregate review
decision, and requested reviewers' stable GitHub IDs (compare with the linked
viewer's GitHub ID). Unknown review collections remain unknown rather than
implying no reviews or review requests. Visible list rows share the board's
batched live mergeability lookup. A known conflict appears as a **Conflicts**
pill on the list row. `hasConflicts` stays unknown until GitHub answers and has no
conflicting-file list. Merge/close actors and times live in existing PR metadata;
older PRs have no actor name until one is received. Only a confirmed reopen
clears the four closing fields; sparse comment updates retain the last known
status and attribution. There is no historical backfill.

To verify, keep a list row, board card, and PR detail open and change the PR in
GitHub. Include a team-owned PR and a PR also stored for your personal account.
In the network panel, confirm a Soup subscription update and no blanket list
refetch. Check a failing check run, review submission, new head commit, merge,
close, and reopen. Replaying unchanged metadata should not produce another Soup
update. Diff and discussion requests remain separate. Commit-status (`status`)
events are not handled by this sync path.

Browser, device, GPU, touch, and connected-trace verification remain user-owned and unverified for this documentation update.

Opening a pull request from Home clears its loaded unread notifications immediately,
including desktop previews, keyboard activation, j/k navigation, and phone taps.
Keyboard browsing marks the row when its debounced preview actually opens;
marking a row done also marks the next PR read when it opens. A failed read
write restores the unread dot; opening the row again retries it. The detail
view also marks the whole pull request read on mount, without an extra delay.

The detail data layer projects stored opening time, author GitHub ID, assignees,
requested reviewers, the combined state-sorted reviewers list, and base/default
branches from the normalized record. Missing review collections remain unknown,
not empty. Requested reviewer IDs determine which requests remain outstanding;
submitted reviews override requests from those IDs. Older rows fill missing
stored fields on their next sync. Read-time linked Macro users are not stored in
Soup metadata and are not fetched through a second PR-record cache.

The redesigned page composes its sources through the shared `usePrDetail`
model. Its optional source-context query projects only `linkedMacroUsers`, which
are absent from the Soup record; no REST title, stack, status, review, comment,
or count enters that cache. Identity context starts independently of Soup and
never blocks stack rendering or the rest of the page. Context queries remain
account/session scoped, refresh for relevant repository pushes, and do not poll.
A failed provider read gets one account-fenced retry, then a persistent notice
offers Retry without hiding the Soup-backed page. Navigation and success dismiss it.
Native stack metadata is stored during GitHub sync and arrives with the Soup PR
record; opening a PR does not fetch its stack from GitHub. The shared PR row stores
provider identities, order, titles and states. Soup hydration resolves Macro IDs
only within the record's source. Changed membership is published for affected PRs,
including departed members, while unavailable provider reads retain stored facts.
The PR page reads this server-owned field without a separate stack query. Derived
branch-chain discovery remains absent because stored head/base fields have no
traversal indexes.

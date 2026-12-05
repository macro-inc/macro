# Pull requests

## Pull requests — `/app/reviews/pr/<foreignEntityId>`

Opening **Reviews** from the mobile dock or its **More** drawer starts on **Pull
requests** (the **All** scope). Explicit review-tab links keep their selected
scope; desktop's default scope remains **Involves me**.

The sidebar **Labels** section lists GitHub labels, not Macro tags. Keep this
section separate from Macro tag lists. GitHub labels are also available in
**Filter pull requests → Label** on desktop and **Open pull request filters →
Label** on phones.

For now, PR mentions (in messages, documents and Magic Chips) and an agent
session's PR chip open the pull request on GitHub, not this view: a new tab on
the web, the system browser in the desktop app. Reviews still opens it here.

Macro-linked GitHub pull requests open inside the Reviews shell, with a Reviews
breadcrumb, PR title/status, linked GitHub metadata, discussion timeline, and Details/Checks
side panel below the top bar. The Checks summary names failed and pending checks
before passes (`1 failed 2 pending 26 passed`), and failed checks list first. Failed
means the conclusions the Reviews board's Failing column counts (`failure`,
`timed_out`, `cancelled`, `action_required`, `startup_failure`). An open PR has a split button in the top bar
beside **Changes** (`[data-pull-request-primary-action]` names its main action).
For a draft the main action is **Ready for review**; otherwise it is **Merge**,
disabled (with a tooltip) until every check has finished with a success, skipped,
or neutral conclusion, so PRs with no checks or with running or failing checks
cannot merge from it.
A known GitHub merge conflict also disables Merge with a conflict reason. Unknown
mergeability does not block merging; GitHub's lazy computation is retried up to
three times, three seconds apart. PR pushes and successful merge, draft, or
state changes refresh the detail's separate mergeability query.
The chevron beside it (**More pull request actions**) offers
**Convert to draft** (non-drafts) and **Close pull request**; there is no
confirmation for either. **Merge** opens a confirmation with the repository, PR
number, and title, then merges on GitHub as the signed-in user through their
linked account. GitHub's permissions and branch protections decide every change;
a refusal appears as a toast with GitHub's reason, and a change refreshes the PR
status in place. Each action refreshes the PR it changed, even when navigation
selects another PR while the request runs. Without a linked GitHub account the
toast points to Settings. A sign-in change expires an open merge confirmation
and prevents pending mutation startup from submitting it as the replacement user.
The existing Merge button uses GitHub's preferred allowed merge method, or the
first allowed method in squash, merge, rebase order. The server rechecks repository
settings before merging and refuses a disabled method; commit text stays GitHub-owned.
Native-stack confirmations explicitly include eligible open downstack PRs. An accepted
request first reports **Merge requested**, not merged. Progress reads back off from two
to thirty seconds and stop on completion or error. Queue admission reports **Added to
the merge queue** and never reports a merge. Failed progress reads expose **Retry status**
in either merge button, even if the PR is no longer eligible for a new merge. Retry only
reads the accepted UUID; it never submits another merge. Accepted operations stay in
memory across navigation for the same sign-in, including responses received after leaving
the page. Outside this recovery state, merged and closed PRs have no split button.
Account changes discard unfinished scope lookups and confirmations before any merge
write; the new sign-in must start its own merge action.
PRs are not tasks and do not appear in the Tasks list. PRs cannot be favorited.
**Ask Macro**, before Share, opens a new agent conversation whose unsent draft
holds the PR chip with the PR's Macro id and GitHub URL; the agent reads the diff
through the SDK's `githubPullRequests`. On touch screens the header's actions wrap
onto their own row below the breadcrumb when it leaves no room for them.
The **Share** button has a **Copy Share Link** button beside it, like other
items. Home's inline preview shows the same Share, pull request action,
Changes, and details controls in the preview header's top right.
The "…" menu beside the PR title (in the Reviews breadcrumb, the standalone
`/app/pr/<id>` page, and PR previews) holds the same changes as the split button,
with **Merge** only when checks pass and no conflict is known, plus **Reopen pull
request** for a closed unmerged PR; then **Copy Link** (the Macro link), **Copy ID**, **Copy
GitHub link**, **Open on GitHub**, and **Copy branch name** when the head branch
is stored.

The timeline retains every submitted review, including repeated reviews by one
person. Bodyless approvals, change requests, and dismissals show compact avatar,
state, and time rows. Reviews with bodies show their state beside the body.
An empty commented review only appears when visible review threads need its
submission anchor. Hide bots also hides bot review events.

PR identity, status, reviews, and stack metadata remain Soup-owned. Opening a PR
loads its complete stored discussion separately by record ID; list pages do not
hydrate thread/comment snapshots. Matching live pushes refresh that discussion
without copying REST metadata into Soup, and reconnect/focus recover missed updates.
PR-related webhooks and ordinary PR sync read thread state inline, at most once
per PR every five seconds. A later-started fetch wins over older in-flight
results. Rate limits and failed reads retain stored discussion; the next PR event
or sync recovers it, without background retries or polling.

The metadata pills beneath the PR title include linked agent sessions, using the
agent sparkle icon. A single session shows its name; several sessions show a
count chip opening a session list. Selecting a session opens it, with Shift-click
on the single-session chip opening another split. The same chip appears in PR
list metadata without activating its containing PR row. Empty links show no chip;
loading or inaccessible session previews are not navigable. PR status pills stay
passive; status filtering uses the Reviews list's Open/Closed sliding tabs and
filter menu.
Opening **Changes** slides a full-height pane in from the right beside the PR details,
including beside the PR top bar rather than underneath it. The PR details shrink
alongside the entry slide instead of eagerly jumping narrower. The Changes pane
has no outer top, right, or bottom border. The PR's `+N −M` diff count pill also
opens the pane when changes are available; it remains a passive count without a
Changes controller or when changes are unavailable.
Closing slides the pane fully off the right edge while expanding the left pane,
without fading in either direction or a final width snap. From full width, the PR
details appear behind the sliding pane, without blank space. Reopening during exit
keeps the same pane mounted.
The pane shell opens before the diff bodies render. Reduced-motion preferences
disable both animations.
The PR breadcrumb and side-panel toggle remain above the left pane. The
**Changes** toggle stays visible in split view, ghost while closed and accent text
on a tinted background while open; clicking it again closes the pane. There is no standalone **Open on
GitHub** button: the pane header has no visible Changes title, and its
`head → base · #N` is one plain-text GitHub link, underlined on hover without a
pill background or icon. GitHub diff totals and five green/red squares appear
beside the PR number in both split and full-width layouts. The squares summarize
the addition/deletion mix; the numbers retain exact totals. At full width, a smaller
PR title appears before the link. Both title and totals come from the existing PR
query; unavailable values stay hidden, without placeholders or captured-count
fallbacks. File headers highlight on hover. When space is tight, the smaller
branch/PR/count metadata wraps below the title, while pane actions stay separate.
The Changes toggle has no diff totals and becomes icon-only below 28rem of header
width, retaining its name, tooltip, and active state. Breadcrumbs keep their existing layout.
The full-height file tree has a fixed header with its file count on the left and
**Hide file tree** on the right. Borderless diff controls float above the diff stack
rather than spanning the pane in a second toolbar. Unified/Split retains text labels
at narrow non-touch widths on the left, with diff collapse/expand and refresh on
the right. Hiding the tree moves its count
and **Show file tree** above the diffs, as described in
[AI Chat](ai-chat.md#reviewing-a-linked-github-pull-request).
Spotlighting changes hides the left pane and its top bar; **Back to the split**
restores the prior divider position and retains the draft, diff state, and scroll.
A PR split 960px or narrower (the 560px its header needs plus the pane's 400px)
opens Changes full-width over the PR instead of as a split inside the split,
without that width toggle; widening restores the requested wide layout and split
ratio. Beside the PR, dragging the divider stops at 560px for the PR.
Narrow file trees start closed. **Show file tree** opens an animated drawer over the
diffs without resizing them, including on phones. File selection, Escape, the
backdrop, or **Hide file tree** closes the drawer and restores focus to its opener.
The drawer does not change the saved wide-tree visibility or preferred width.
Closing releases the drawer's dialog handlers immediately while its inert visual
frame finishes exiting, so rapid reopening does not restore focus to a stale opener.
The file tree has its own draggable, keyboard-resizable divider and remembers its
width locally. Tree visibility uses the sidebar's shared width transition while
retaining directory state and diff owners. Reduced motion skips this transition.
The divider remains visible but inert through the tree's exit. Resizing the outer
split or viewport settles active tree motion before applying the new geometry.
**Copy path** briefly shows a non-pulsing success checkmark without collapsing
the file. The PR viewer stays read-only and does not offer agent review notes.
Copy Link from a PR in Quick Access copies `/app/reviews/pr/<foreignEntityId>`.
Old `/app/pr/<foreignEntityId>` links redirect to Reviews. Check a copied link,
a PR opened from a list or agent session, a second split, breadcrumb return,
side-panel toggle, and phone layout. If no GitHub data loads, the detail shows
an error banner with a Retry button; pressing it refetches the PR in place.
Description screenshots hosted on GitHub (including `blob/…?raw=true` links)
render in the body, in the browser and the desktop app; they must not show
"This image could not be found."

The PR page and Reviews list read the same normalized GraphQL Soup records.
The page uses an exact internal-record-ID Soup query, so subscription updates
reach its title, checks, timeline, and status without a separate REST record cache.
The `github_pull_request_updated` gateway message updates mention/chip caches
and calls `recordExternalWrite` to fence older in-flight Soup responses,
including empty flat or grouped pages. The shared exchange owns recovery; the
client never overlays or optimistically writes PR metadata.
Mention/chip freshness is compared per stored record, so a newer personal copy
does not suppress an update to a team copy of the same GitHub pull request.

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

Native stack metadata is stored during GitHub sync and arrives with the Soup PR
record; opening a PR does not fetch its stack from GitHub. The shared PR row stores
provider identities, order, titles and states. Soup hydration resolves Macro IDs
only within the record's source. Changed membership is published for affected PRs,
including departed members, while unavailable provider reads retain stored facts.
The PR page reads this server-owned field without a separate stack query. Derived
branch-chain discovery remains absent because stored head/base fields have no
traversal indexes.

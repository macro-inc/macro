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

Macro-linked GitHub pull requests open inside the Reviews shell. The docked app
sidebar keeps its normal collapse and expand behavior. The PR page has text-only
**Overview** and **Changes** tabs, with GitHub addition/deletion totals on Changes
when space allows and no Overview count. Switching tabs replaces the content
in the same pane; it does not open a nested split.
Old `/app/pr/<foreignEntityId>` links still redirect into Reviews, and copied
links use `/app/reviews/pr/<foreignEntityId>`.

## Header and Details

The lifecycle icon shows open, draft, merged, or closed. The header's top fade
also reflects requested changes and failing checks, without replacing the
lifecycle icon. The main title wraps; the top-bar title and breadcrumbs truncate
on one line. Its checks icon summarizes stored check runs; activating it opens a
checks-only dialog at its bounded 80dvh height, with a wider surface, 24px outer
padding, and 36px desktop rows (44px on touch). Its header stays fixed. The list
fits as many rows as its available height permits, with **Show more/less** for
additional rows. Phones retain a drawer.

The pills show the author, opened date when known, a GitHub link, branch names,
linked tasks, and GitHub labels. The GitHub link retains its number and external
link icon at narrow widths. When the base is the default branch, clicking the
head-only branch pill copies its name and shows the standard copied feedback.
For non-default bases, the pill opens the full head and base names with separate
copy actions. All header-pill icons use equal end and vertical insets.
Optional backend data stays hidden until available; missing dates or reviewers
are never guessed.

At 1224px of PR-pane width, Overview can dock **Details** on the right. The
header toggle remembers whether the column is shown without moving the text's
left edge. Below that width, and always on Changes, the toggle opens the floating
Details popover anchored below its toggle instead of at the window edge.
Escape or the toggle closes it. Its transient open state is independent of
the remembered docked-column choice. On phones, the Info island
opens Details in a drawer. The drawer reuses the same checks, reviewer, stack,
label, and linked-work lists with touch-size rows. Missing sections stay hidden.

Above 1440px of PR-pane width, the header and content use a centered 1376px
container with side hairlines beneath the band. The band's one fade spans the
full PR pane behind the title, pills, and transparent tabs. The normal top bar
never carries the tint. Only the scrolled status strip adds its own fill, fade,
and bottom border. All breakpoints use the PR pane,
not the browser window, so split panes and the app sidebar remain supported.

## Overview

Overview shows the GitHub Markdown description, then collapsible **Discussion**
and the merge box. Long bodies collapse behind **Show more**. GitHub-hosted
description and comment images use the shared Markdown image handling. **Hide
bots** removes bot comments while preserving human replies. A human reply from
a bot-rooted thread has an expandable reply-context line that reveals the root
bot message. Submitted reviews show their available state, including compact
body-free events. Stored review comments retain their thread grouping and file
reference. Suggested-change fences render as display-only suggestion blocks.

The merge box summarizes checks. Lists order pending checks first, show up to
five rows initially, and offer **Show all checks** for the rest. Each row shows
status, duration, and an external link. Its merge
action stays gray and disabled while unavailable; only an active merge is green.
An author's pending reviewers appear when reviewer data is available. Existing
merge, draft, close, and reopen actions keep GitHub's permission and branch
protection checks. Merge asks for confirmation, and refusals use the existing
toast feedback. **Ask Macro**, sharing, and the title menu retain their existing
app actions. Ask Macro, the shared Share action, and Details sit at the top bar's
right end. Phone title menus also include Ask Macro and existing lifecycle actions.
PRs remain separate from Tasks and cannot be favorited.

## Changes

Changes displays the captured patch through the shared diff renderer. The file
tree docks on the right from 1162px of PR content-container width; below that the tree
opens in a popover. Search and filters belong to its header. Selecting a file
reveals that file in the diff. Hiding the tree gives its width back to the diff.
This PR-specific composition does not change the agent-session Changes pane.

One main-content background and page scroller serve Overview and Changes. The
whole diff region has its own background. The title band scrolls naturally;
the top bar stays visible, and the existing tabs pin at the page's top edge.
The diff toolbar, file headers, and docked tree stick to that same page
scroller, not an inner diff scroller. The toolbar keeps Unified/Split visible,
with Split disabled below 802px instead of hiding the control. At 400px and
below, the shared Dropdown menu contains the layout choices and grouped
collapse/expand-all and refresh actions. Below 802px, file cards reach both page
edges while toolbar gutters remain. Each file header shows its name before
its directory, status, addition/deletion totals, copy-path action, and stored
review-comment count. Clicking non-interactive header space expands or collapses
the file; buttons, checkboxes, and links keep their own actions. Folder rows use
one leading icon and a whole-row toggle, without a trailing disclosure button.
Sticky file headers are opaque; the file-tree header matches the toolbar
background. Changes does not add a back button.
New captures expand files with at most 40 changed lines; explicit collapse
choices for that capture take precedence.

The top bar does not auto-hide in either tab. After the title and pills scroll
out, desktop's band tab row becomes option C's full-width status strip: lifecycle
icon, PR number, checks-dialog trigger, optional stack pill, the same Tabs pill,
and Merge. The row remains 48px tall with a shared state fade and bottom hairline.
It switches at the measured title/pill boundary (typically about 86px), not on
scroll direction. Details and the file tree always start below the strip.
Under the persistent top bar, the strip sticks at 0px, the Changes toolbar and
tree header at 48px, and file headers at 96px. Narrow desktop panes retain the
strip; below 600px, tabs keep both labels but omit Changes totals, while Merge
uses its compact icon variant. At 400px the toolbar menu rules also apply. Phones keep
their islands and pinned touch tabs without a status strip. Each tab restores
its own page scroll position, and phone diff content clears the bottom island.

## Unavailable review capabilities

Stack chains, timeline pushes, merge-when-ready, re-running checks, commenting,
replying, pending review comments, submitting reviews, resolving threads,
committing suggestions, viewed-file state, commit statuses, required checks, and
linking tasks from this page require additional backend support. Their typed
sources return no data and their actions are hidden or unavailable; the page
does not claim to persist local substitutes.

Development previews can enable synthetic states with `?pr-samples=1`. The
choice is remembered for the session; `?pr-samples=0` turns it off. The switch is
restricted to local Vite development and the hosted development environment.
Sample actions change only sample state and never write to GitHub. Use neutral
sample records to inspect the review island, review form, sheets, and missing
backend states. Sample mode is unavailable against production.
Use `pr-scenario` with `open`, `draft`, `merged`, `closed`, `changes-requested`,
`failing-checks`, `review-draft`, or `file-progress`. Author merge states use
`author-merge` (running), `author-failing`, `author-waiting` (passed checks),
and `author-ready`; reviewer states use `reviewer-merge` (running),
`reviewer-failing`, and `reviewer-ready`. Reload after changing the scenario.
The sample changeset contains 12 files; `file-progress` starts with three viewed.
Draft file comments remain separate until review submission. Replies retain
thread anchors, and resolving a sample thread removes all its replies.
Sample mode disables live sharing instead of forwarding a real entity.
Its safe state menu supports ready-for-review, draft, close, reopen, and merge
without offering generic actions against a synthetic entity.

Browser and touch verification use the running preview. Check tab alignment,
sidebar-open and collapsed widths, a second split, Details docking and Escape,
branch copying, check links, hide-bots behavior, whole-page scrolling and sticky
controls, narrow diff controls, phone safe areas, and drawer focus restoration.
A failed first load
shows a local Retry control without blanking unrelated app chrome.
Description screenshots hosted on GitHub (including `blob/…?raw=true` links)
render in the body, in the browser and the desktop app; they must not show
"This image could not be found."

PR metadata changes should update an already loaded Reviews list row and the
linked agent session's PR status without reloading the page. To verify, keep
both rows visible and change the PR in GitHub; check the status after the
webhook arrives. Include a team-owned PR and a PR also stored for your personal
account. In the network panel, confirm the update arrives on the Soup GraphQL
subscription without triggering a refetch of every Soup list. Replaying an
unchanged webhook should not produce another Soup update. The PR detail's
separate diff and discussion requests are outside this subscription behavior.

Opening a pull request from Home clears its loaded unread notifications immediately,
including desktop previews, keyboard activation, j/k navigation, and phone taps.
Keyboard browsing marks the row when its debounced preview actually opens;
marking a row done also marks the next PR read when it opens. A failed read
write restores the unread dot; opening the row again retries it. The detail
view also marks the whole pull request read on mount, without an extra delay.

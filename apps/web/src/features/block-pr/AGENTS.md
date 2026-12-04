# Pull request detail

## What it is

The PR feature owns the Reviews-hosted and standalone PR page, with Overview
and Changes tabs over stored GitHub data. Legacy components remain in the tree
for reference; the routed page uses the redesigned composition.

## Start here

- `route-views.tsx`: standalone route entry.
- `context/pr-page-read-model.ts` and `pr-page-actions.ts`: typed read and write contracts.
- `queries/pr-page-source.ts`: production adapter over stored records and existing live actions.
- `data/pr-detail.ts`: common normalized Soup record, live mergeability/options, and opt-in provider context.
- `pr-page.tsx`: production entry and the single desktop/mobile switch.
- `views/shared/pr-page-content.tsx` and `views/shared/pr-status-tint.css`: shared page scroller, CSS-owned status tint, and sticky tabs.
- `views/pr-page-top-bar.tsx`: always-visible desktop title/actions and anchored Details.
- `views/pr-slim-bar.tsx`: desktop Slim bar D and the shared band tab row.
- `views/shared/pr-file-navigation.tsx`: shared file controls and the phone island part, separate from desktop placement.
- `primitives/create-pr-page-layout.ts`: measured docking mode and saved Details preference.
- `views/shared/pr-page.docs.tsx`: isolated component-state examples in the UI gallery.
- `views/mobile/pr-page-frame.tsx`: measured collection-detail header ownership and edge-to-edge phone scroll insets.
- `views/shared/pr-page-pager.tsx`: the phone Pager's shared UI controller/part, header collapse and saved content depths.
- `views/mobile/pr-details-drawer.tsx` and `pr-branch-sheet-content.tsx`: phone Details/checks and branch sheets.
- `pr-checks-dialog.tsx`: checks-overlay state and desktop/touch switch; its views share grouped check rows and filters.
- `views/pr-review-island.tsx`: gated desktop review island; `views/shared/pr-file-navigation.tsx` exports phone review-island content.
- `primitives/pr-merge-state.ts`: M2 blocker priority, viewer-role selection, and stored review metadata.
- `primitives/create-pr-checks-view.ts`: shared checks filtering/expansion for overlays and in-drawer navigation.
- `views/shared/pr-merge-box.tsx` and `pr-reviewers.tsx`: M2 and Trial D compositions.
- `data/queries.ts`: exact-ID GraphQL Soup projection; never restore the retired REST PR-record cache.
- `data/pr-changes.ts`: storage changeset and patch adapter.
- `primitives/create-pr-actions.ts`: existing merge, draft, and state writes.
- `views/PrDetail.tsx`: retained legacy implementation and integration helpers.

## Scope

- Owns the PR header, Overview conversation, merge status, Details surfaces,
  and PR-specific Changes layout.
- Shared diff rendering belongs to `components/diff-view`.
- Agent-session Changes belongs to `features/changes`; preserve its behavior.

## Gotchas

- Measure docking and compact layouts against the PR pane, never the window.
- Keep one typed page read model and actions contract; expose missing backend
  capabilities as absent data and unavailable actions, never optimistic fiction.
- Treat backend additions as optional until their data-layer change is present.
- Keep Soup authoritative for the PR record, stack and review metadata; project stack rows and source-visible record IDs from its stored snapshot without a separate request. Limit usePrDetail's opt-in sourceContext to linked identities absent from Soup, start it from the record ID independently of Soup, and never cache a REST record or stack there. Refresh identities independently on matching repository pushes, without polling or action-triggered PR-record refetches. Keep identity failures nonblocking and expose a lifecycle-owned persistent Retry notice after the bounded retry.
- Keep lifecycle and native auto-merge/queue actions in the existing REST mutation layer, with pending controls, error toasts, account fences, accepted-work recovery and recordExternalWrite; soupUpdates alone supplies confirmed record changes. Keep mergeability and merge options as live TanStack reads.
- Keep sample fixtures in gallery previews and tests only; URL parameters and session storage never switch routed PR data or actions.
- Reuse heading-free lists at compact (30px) and touch (44px) density; put section
  chrome in each consumer.
- Keep the lifecycle status icon independent of checks/review band tint.
- Anchor floating Details to its toggle and keep its transient state separate from the docked Overview preference; reuse SidePanel transitions only for user toggles, retain dock space through toggle exit and honor reduced motion. Tab/mode switches show and hide Details instantly.
- Open title and View all checks actions in C1: a 640px desktop dialog at fixed min(45rem, calc(100dvh - 10rem)) height across filters, or the unchanged phone half/full native drawer. Keep title/tabs fixed and only the list scrolling; center one translated empty line in its available space for every filter, including zero checks. Details checks stay pending-first and capped at five rows.
- Keep the normal top bar visible; use Slim bar D after the measured title/pill boundary, never directional hide/reveal.
- Use one page scroller and background for Overview and Changes; mark its content with panel Layer depth={1}, then raise nested surfaces relatively. Keep toolbars, file headers and the tree sticky against that scroller.
- Size title/actions with real DOM flex wrappers; desktop HeaderIsland returns a fragment and drops layout classes.
- Keep C1 check rows 36px on desktop and 44px in the sheet; keep filter icons static and every unfinished row's running spinner warning-gold. Use one level of job groups split at the first ' / ' in every filter, with suffix-only rows and one full-name ungrouped tail. Start all jobs expanded; order jobs and rows failed, running, then completed while retaining provider order within each priority. Reuse PrDetailsSection for name, adjacent caret and its supported small count, without a header state icon; set the sheet's sidebar row-height token to 44px for touch targets and keep skipped/neutral distinct from passes.
- Compose the same M2 from raised Card slots, CheckStateIcon and existing Buttons on desktop and phone; retain ambient shadow without outlines/rules. Raise the main Card by offset={2} and use its bg-surface; put checks on bg-inset without another shifted Layer, keeping 6px gutters/radius. Summarize completed nonblocking checks, including skipped/neutral. Keep only available controls in the footer, with Merge when ready on the left and Merge buttons on the right.
- Prioritize draft, conflicts, failed checks, requested changes, pending reviews, then running checks; let unknown mergeability and zero checks pass when no known requirement blocks.
- Apply the page readiness guard to the header menu and Merge buttons, and recheck requirements, target, and account after confirmation; retain the legacy checks-only policy for other hosts.
- Use Trial D's 30px/44px rows, 20px avatars, adjacent fixed icon slot, translated accessible state labels, and the standard bottom tooltip; sort by state then name and show observed approved/total progress.
- Paint the 450px status tint in `views/shared/pr-status-tint.css`: `data-pr-status` selects semantic state and nearest `data-theme-light` boundary supplies the theme peak. Keep page and pinned-strip slices CSS-owned; extend page paint 200px above the scroll origin for overscroll. Measure activation against title/pills, not live scrollTop; give stuck toolbars plain Layer-relative bg-surface through shared `createStickyDisplacement` with explicit scroller, natural-position marker, and resize-target refs. Never query PR DOM selectors for sticky owners or add fixed attachment, filters, or scroll-driven gradient writes.
- Group PR sections with spacing, typography and surfaces, not structural borders; retain only control/pill, app panel, overlay and floating review-island outlines. Give each PR file one rounded borderless Layer-relative bg-surface container for its opaque sticky header and diff, using the filled Card at fileOffset={2} and preserving shared agent-session defaults. Raise nested suggestion/comment surfaces relative to their enclosing Layer.
- Reuse SidePanel.HeaderActionsOutlet, ShareTrigger, and SidePanel.Toggle in the standard right-aligned header group; keep titles/icons single-line and non-shrinking respectively.
- Keep full-size mounted Tabs with Changes totals at the left of desktop's 48px D strip, followed by an icon-sm scroll-to-top Button; show the available lifecycle action at the right. Hide strip metadata and merged/unavailable lifecycle actions, switch instantly, and respect reduced motion when scrolling.
- Preserve the full phone Changes label in equal-width tabs with Tabs' prioritizeLabel option; clip its whole DiffCounts accessory only when it cannot fit, retaining totals in the accessible name through intrinsic CSS wrapping rather than JS measurements.
- Use Pager.Root/PagerSwipeGestures with 24px edgeInset; shared Pager admission excludes horizontal scrollports, editing, modal surfaces, and `data-pager-swipe-ignore`. Add only phone/sheet gating in canStart, cancel on leaving phone mode, and keep non-phone touch selection instant. Use one native scroller/header with shared collapse and independent content depths; compensate incoming body/sticky offsets and commit traced tap/gesture selection synchronously without history pushes.
- Use the accepted FE-66 Layer-depth-2 chip frame at 28px desktop/36px touch with 16px/20px icons and concentric insets; give branches 6px/8px leading content padding, preserve GitHub label-dot layout and show the copy icon only for copy-only branches.
- Drop empty commented review wrappers without losing submission ordering, render bodyless decisions as compact events, and nest retained reviews' inline threads without changing reply chains. Keep Discussion collapsible and show expandable hidden-bot root context without nesting rails. If Hide bots empties the feed, show the plural hidden count and a Show action that disables filtering; a genuinely empty feed shows only No comments yet.
- Keep Unified/Split directly visible from 720px of non-phone PR pane width; show Unified only below it. Hide phone diff mode and toolbar controls; put Collapse all/Expand all and Refresh in the accessory review island's More menu. Never put layout selection in More. Keep grouped collapse/refresh actions at 400px for non-phone panes and full-container file cards.
- Preview unloaded Changes with shared PrChangesSkeleton file Cards at offset={2}, 48px headers, loaded stack gutters/gaps/radii and ListSkeleton line parts on both desktop and phone.
- Opt PR file headers into whole-header collapse without intercepting actions; use whole-row folder toggles with a passive trailing caret on hover/focus-visible, always visible on touch, preserving agent-session disclosure defaults.
- In inline previews, contribute PR title/actions through SplitHeaderScope instead of adding a second top-bar row; retain the normal split top bar and pane-owned width rules.
- Reuse PrCheckRunRow for every check list: link the whole row to a known URL in a new tab, keep rerun buttons outside it and missing-URL rows noninteractive. Give failures no row fill; status icons carry state. Reserve a small ArrowUpRight slot directly after linked check names and reveal the icon only on hover/focus-visible, without shifting names or durations. Keep running tracks contrasting, and use a normal system caret-right on View all checks with the existing success icon for the successful summary.
- Reuse PrDetailsSection for every desktop Details header, including Reviewers, with identical insets and typography. Show no Checks summary in Details, keep the state-count tooltip on the title icon and ring only in the checks-only sheet, use x/n for Stack and no Labels count, and keep 20px section gaps. Reuse shared Button and Tabs keyboard-only focus-visible indicators, including forced-colors outlines.
- Register a pane-owned measured phone header for collection details without an existing scope. Keep the opaque frame and one scroller edge-to-edge; reserve the measured header/safe-area inset in the band and pin tabs below the islands. Reset only the content body's consumed top inset. Attach short Overview's M2 at the visible bottom; let long content scroll normally. Keep the inset inside the in-flow phone M2, and retain measured bottom chrome clearance on Changes and Overview error states. Use list Back, circular Details, --mobile-chrome-gutter across content and file Cards, and an always-mounted accessory region to suppress New.
- Keep phone Details-to-checks navigation in one MobileDrawer Root with Back to Details, native [0, 0.5, 1] snap points and FixedContent fitSnapPoint. Reuse shared 44px disclosure rows. Details contains only its guarded state-appropriate primary Merge, Ready for review, or Reopen control; omit convert-to-draft and close. In the title drawer, group lifecycle and Ask Macro actions separately with 16px gaps and no dividers; omit Share from Details. Keep touch-size identities and whole-row branch copying with CopyFeedback.
- Forward Home's list-return callback through PrPage; use Reviews' CollectionPanes return-to-list context when no callback is supplied. Preserve the parent's Reviews scope; replace phone Changes layout entries and the explicit Reviews list-return entry, retaining desktop and agent-session push defaults.
- Opt the common phone PR scroller into app-owned useScrollDock only here; pass overlay/restoration guards and suppress programmatic file navigation and tab restores. Keep generic dock state at FloatRegionHost and reuse its accessory motion.
- Show the review island only for populated Changes. Prefix the position trigger with the system File icon, reuse the canonical popover search on desktop and the tall filled PickerSheet search on phone, omit the toolbar tree on phone, and keep one arrow pair usable without viewed/review writes; switch that pair to unviewed navigation and show progress/filter only when viewedFiles and markViewed both exist. Treat absent position as file one for all-file navigation, but preserve an absent active path for unviewed navigation. Gate Finish review/Review on submitReview.available().
- Keep phone FloatRegion and Files/Review drawers parent-owned. Compose PrPhoneReviewIslandContent with onFiles/onReview and onFile; route file jumps through the phone pager/dock owner, and put case-insensitive search above the touch PrFileList.
- Render localized too-large diff notices only from patchOmitted/truncated metadata, not byte size or a missing/pending patch. Keep mixed text/binary or partial captures as file cards; use the view-level notice when every file is explicitly text-omitted or an empty capture explicitly reports global truncation. Prioritize patch errors/retry, preserve binary/loading and not-ready reasons, and reuse headBlobUrl with head/base SHA. Hide file-jump controls when no file list renders.
- Match desktop Overview author rows to channel text-sm/font-medium and --user-icon-width avatars; preserve touch sizing and compact hidden-bot context.
- Scale desktop band title padding pt-5/6/7/8 and below-tabs flow space h-0/1/2/3 at named PR-container widths 720/1224/1441; leave phone unchanged. Measure activation from the real title/pills, exclude bottom spacing from the 48px sticky row and keep the page gradient at 450px.
- Keep the phone M2 in normal Overview flow, full-width and square to the viewport edges. Its Card owns the internal bottom inset; never float, fix, or overlay the merge box. Match loaded Overview geometry in `pr-overview-skeleton.tsx`, including its title, pills, discussion, Card, and inset.
- Keep PR-specific anchor/hunk matching in primitives/pr-comment-diff.ts: prefer current then original line, respect known diff sides and reject ambiguous hunks. Reuse captured-diff-excerpt.ts and DiffExcerpt.tsx for code windows; put a thread's file:line link on its own first body line, after the header and before comment content.
- Label review comments with no current line and a retained originalLine as Outdated using the small violet Badge and existing same-hue inset ring; preserve original-line anchors and leave warning-gold for running checks.
- Reuse CollapsibleSection for timeline thread disclosures with native keyboard activation; top-align the avatar and one header row containing the name-over-timestamp stack, then the caret in a first-line-height box, then the Outdated label, without a header file link or count.
- Show a separate final reply-count line only on closed threads with replies; use the existing i18n count-message pattern, hide zero counts and keep file links/content inside the expanded body.
- Keep thread choices at PrPageProvider by account/page/canonical root, default outdated threads closed and others open, and extend only the centralized collapse condition when a real resolved flag arrives; never infer resolution from outdatedness.
- Restore linked sessions through PrAgentSessionsContent's app-owned header-action/body slot; preserve URL-keyed queries and link/unlink guards, show a compact saved-view-style title/description/secondary Link session empty state, and use a header add icon once populated.
- Open stack rows through in-app PR navigation with equal horizontal/vertical padding and background-only selection; use source-visible record IDs from the stored Soup snapshot. Resolve provider-only rows from existing cached IDs only, never the unbounded by-source service lookup. Fence completion by account/page/intent/lifetime and report failure only for the current request; newly synced IDs arrive through Soup updates.
- Reuse ScrollArea Root/Viewport/Scrollbar for page, Details, tree, picker, and checks scroll regions; preserve native refs and sticky ownership, keep phone ScrollBody as Viewport's as part, and pad checks content at the bottom. Filter the checks before grouping jobs and keep Details' pending-first list flat.
- Validate saved external destinations with core getAllowedHttpUrl; keep running check clocks lifecycle-owned and stop completed-row timers.
- Render GitHub PR descriptions and comment bodies through normalizeGithubMarkdown and StaticMarkdown; preserve image handling, thread grouping, notification reads, sharing and existing confirmations.

## Checks

- From `apps/web`, run `bun run test -- src/features/block-pr src/features/changes`.
- Run `just check` and `just check full` from the repository root.
- Extend main-existing tests only; do not add test files or test-only source dependencies.
- When browser checks are delegated to the user, keep the requested preview
  running and report browser/touch and connected-trace verification as skipped.
- Treat retained browser-test fixtures as coverage for legacy Markdown/sliding Changes, not the redesigned tabbed page.

## Related

- Rules: `.agents/rules/web/`; architecture: `docs/architecture/frontend-features.md`.
- Walkthrough: `docs/agent-guide/pull-requests.md`.

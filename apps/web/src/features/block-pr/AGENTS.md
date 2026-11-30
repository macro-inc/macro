# Pull request detail

## What it is

The PR feature owns the Reviews-hosted and standalone PR page, with Overview
and Changes tabs over stored GitHub data. Legacy components remain in the tree
for reference; the routed page uses the redesigned composition.

## Start here

- `route-views.tsx`: standalone route entry.
- `context/pr-page-read-model.ts` and `pr-page-actions.ts`: typed read and write contracts.
- `queries/pr-page-source.ts`: production adapter and development-sample boundary.
- `pr-page.tsx`: production entry and the single desktop/mobile switch.
- `views/shared/pr-page-content.tsx`: shared page scroller, fixed-length scrolling page tint, and sticky tabs.
- `views/pr-page-top-bar.tsx`: always-visible desktop title/actions and anchored Details.
- `views/pr-slim-bar.tsx`: desktop Slim bar D and the shared band tab row.
- `views/shared/pr-file-navigation.tsx`: shared file controls and the phone island part, separate from desktop placement.
- `primitives/create-pr-page-layout.ts`: measured docking mode and saved Details preference.
- `views/shared/pr-page.docs.tsx`: isolated component-state examples in the UI gallery.
- `views/mobile/pr-page-frame.tsx`: measured collection-detail header ownership and edge-to-edge phone scroll insets.
- `views/shared/pr-page-pager.tsx`: the phone Pager's shared UI controller/part, header collapse and saved content depths.
- `views/mobile/pr-details-drawer.tsx` and `pr-branch-sheet-content.tsx`: canonical phone sheets and nested checks navigation.
- `pr-checks-dialog.tsx`: checks-overlay state and desktop/touch switch; its views share grouped check rows and filters.
- `views/pr-review-island.tsx`: gated desktop file picker and shared file navigation; exports `PrPhoneReviewIslandContent` for the phone parent.
- `primitives/pr-merge-state.ts`: M2 blocker priority, viewer-role selection, and stored review metadata.
- `primitives/create-pr-checks-view.ts`: shared checks filtering/expansion for overlays and in-drawer navigation.
- `views/shared/pr-merge-box.tsx` and `pr-reviewers.tsx`: M2 and Trial D compositions.
- `data/queries.ts`: stored PR detail adapter.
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
- Restrict synthetic samples to the existing local/hosted development check;
  sample actions must not call live mutations.
- Reuse heading-free lists at compact (30px) and touch (44px) density; put section
  chrome in each consumer.
- Keep the lifecycle status icon independent of checks/review band tint.
- Anchor floating Details to its toggle and keep its transient state separate from the docked Overview preference; reuse SidePanel transitions only for user toggles, retain dock space through toggle exit and honor reduced motion. Tab/mode switches show and hide Details instantly.
- Open title and View all checks actions in C1: a 640px desktop dialog at fixed min(45rem, calc(100dvh - 10rem)) height across filters, or the unchanged phone half/full native drawer. Keep title/tabs fixed and only the list scrolling; center one translated empty line in its available space for every filter, including zero checks. Details checks stay pending-first and capped at five rows.
- Keep the normal top bar visible; use Slim bar D after the measured title/pill boundary, never directional hide/reveal.
- Use one page scroller and background for Overview and Changes; mark its content with panel Layer depth={1}, then raise nested surfaces relatively. Keep toolbars, file headers and the tree sticky against that scroller.
- Size title/actions with real DOM flex wrappers; desktop HeaderIsland returns a fragment and drops layout classes.
- Keep C1 check rows 36px on desktop and 44px in the sheet; keep filter icons static and row icons animated, fold Passed in All while checks fail or run, open the selected state group immediately, and keep skipped/neutral checks under Other without counting them as passes.
- Compose the same M2 from raised Card slots, CheckStateIcon and existing Buttons on desktop and phone; retain ambient shadow without outlines/rules. Raise the main Card by offset={2} and use its bg-surface; put checks on bg-inset without another shifted Layer, keeping 6px gutters/radius. Summarize completed nonblocking checks, including skipped/neutral. Keep only available merge-when-ready and Merge controls in the right-aligned footer.
- Prioritize draft, conflicts, failed checks, requested changes, pending reviews, then running checks; let unknown mergeability and zero checks pass when no known requirement blocks.
- Apply the page readiness guard to the header menu and Merge buttons, and recheck requirements, target, and account after confirmation; retain the legacy checks-only policy for other hosts.
- Use Trial D's 30px/44px rows, 20px avatars, adjacent fixed icon slot, translated accessible state labels, and right-side tooltip; sort by state then name and show observed approved/total progress.
- Paint one absolute, full-pane-width 450px page gradient using step-2 B on desktop and D on phone, semantic peaks, oklab mixes and oklch interpolation. Keep layout wrappers transparent and real surfaces filled. Freeze only opaque strip/tab covers to the activation slice, never live scrollTop. Detect toolbar sticking from its rendered top relative to its real scrollport and computed sticky inset, never the strip threshold; use plain Layer-relative bg-surface only while stuck. File headers keep their solid file surface. Never add fixed attachment, filters or scroll-driven gradient style writes.
- Group PR sections with spacing, typography and surfaces, not structural borders; retain only control/pill, app panel, overlay and floating review-island outlines. Give each PR file one rounded borderless Layer-relative bg-surface container for its opaque sticky header and diff, using the filled Card at fileOffset={2} and preserving shared agent-session defaults. Raise nested suggestion/comment surfaces relative to their enclosing Layer.
- Reuse SidePanel.HeaderActionsOutlet, ShareTrigger, and SidePanel.Toggle in the standard right-aligned header group; keep titles/icons single-line and non-shrinking respectively.
- Keep full-size mounted Tabs with Changes totals at the left of desktop's 48px D strip, followed by an icon-sm scroll-to-top Button; show the available lifecycle action at the right. Hide strip metadata and merged/unavailable lifecycle actions, switch instantly, and respect reduced motion when scrolling.
- Preserve the full phone Changes label in equal-width tabs with Tabs' prioritizeLabel option; clip its whole DiffCounts accessory only when it cannot fit, retaining totals in the accessible name through intrinsic CSS wrapping rather than JS measurements.
- Keep phone paging on Pager.Root/PagerSwipeGestures with 24px edgeInset, native vertical direction locking and canStart rejection for horizontal scrollports, editing and sheets. Gate motion with isMobile and cancel when phone mode ends; keep non-phone touch selection instant. Use one shared native scroller/header with shared collapse and independent content depths; compensate incoming body and sticky offsets, use overflow:clip on the Pager, and commit traced tap/gesture selection synchronously without history pushes.
- Use the accepted FE-66 Layer-depth-2 chip frame at 28px desktop/36px touch with 16px/20px icons and concentric insets; give branches 6px/8px leading content padding, preserve GitHub label-dot layout and show the copy icon only for copy-only branches.
- Keep Discussion collapsible and show expandable hidden-bot root context without nesting rails. If Hide bots empties the feed, show the plural hidden count and a Show action that disables filtering; a genuinely empty feed shows only No comments yet.
- Keep Unified/Split directly visible from 720px of non-phone PR pane width; show Unified only below it. Hide phone mode UI entirely and keep phone diffs unified. Never put layout selection in More. Keep grouped collapse/refresh actions at 400px and full-container file cards.
- Preview unloaded Changes with shared PrChangesSkeleton file Cards at offset={2}, 48px headers, loaded stack gutters/gaps/radii and ListSkeleton line parts on both desktop and phone.
- Opt PR file headers into whole-header collapse without intercepting actions; use whole-row folder toggles with a passive trailing caret on hover/focus-visible, always visible on touch, preserving agent-session disclosure defaults.
- In inline previews, contribute PR title/actions through SplitHeaderScope instead of adding a second top-bar row; retain the normal split top bar and pane-owned width rules.
- Reuse PrCheckRunRow for every check list: link the whole row to a known URL in a new tab, keep rerun buttons outside it and missing-URL rows noninteractive. Give failures no row fill; status icons carry state. Keep running tracks contrasting, and use a normal system caret-right on View all checks with the existing success icon for the successful summary.
- Use sidebar CollapsibleSection carets/insets with plain muted right-side progress/totals, not badges; reduce Details section gaps to 20px. Keep shared keyboard focus-visible styling on Tabs.
- Register a pane-owned measured phone header for collection details without an existing scope. Keep the opaque frame and its one scroller edge-to-edge; reserve the measured mobile header/safe-area inset inside the shared band, pin tabs below the islands, and preserve screen-top tint. Reset only the content body's consumed top inset and retain measured bottom chrome clearance around every content state. Keep explicit list Back, circular Details, --mobile-chrome-gutter across title/pills/tabs/Overview/Changes controls and file Cards, and an always-mounted accessory region to suppress New; use canonical Details/branch drawer groups at 16px gaps with roomy Handle padding.
- Keep phone Details-to-checks navigation in the same MobileDrawer Root with Back to Details; use native [0, 0.5, 1] snap points and FixedContent fitSnapPoint, not custom drag code. Reuse shared mobile disclosure rows for all checks groups with trailing carets and uniform 44px rows. Put guarded lifecycle actions first in Details, Ask Macro separately, omit Share and retain 16px group gaps without dividers. Use touch-size conversation identities and whole-row branch copying with CopyFeedback.
- Forward Home's list-return callback through PrPage; use Reviews' CollectionPanes return-to-list context when no callback is supplied. Preserve the parent's Reviews scope; replace phone Changes layout entries and the explicit Reviews list-return entry, retaining desktop and agent-session push defaults.
- Opt the common phone PR scroller into app-owned useScrollDock only here; pass overlay/restoration guards and suppress programmatic file navigation and tab restores. Keep generic dock state at FloatRegionHost and reuse its accessory motion.
- Show the review island only for populated Changes. Prefix the position trigger with the system File icon, reuse the canonical popover search on desktop and the tall filled PickerSheet search on phone, omit the toolbar tree on phone, and keep one arrow pair usable without viewed/review writes; switch that pair to unviewed navigation and show progress/filter only when viewedFiles and markViewed both exist. Treat absent position as file one for all-file navigation, but preserve an absent active path for unviewed navigation. Gate Finish review/Review on submitReview.available().
- Keep phone FloatRegion and Files/Review drawers parent-owned. Compose PrPhoneReviewIslandContent with onFiles/onReview and onFile; route file jumps through the phone pager/dock owner, and put case-insensitive search above the touch PrFileList.
- Render localized too-large diff notices only from patchOmitted/truncated metadata, not byte size or a missing/pending patch. Keep mixed text/binary or partial captures as file cards; use the view-level notice when every file is explicitly text-omitted or an empty capture explicitly reports global truncation. Prioritize patch errors/retry, preserve binary/loading and not-ready reasons, and reuse headBlobUrl with head/base SHA. Hide file-jump controls when no file list renders.
- Match desktop Overview author rows to channel text-sm/font-medium and --user-icon-width avatars; preserve touch sizing and compact hidden-bot context.
- Scale desktop band title padding pt-5/6/7/8 and below-tabs flow space h-0/1/2/3 at named PR-container widths 720/1224/1441; leave phone unchanged. Measure activation from the real title/pills, exclude bottom spacing from the 48px sticky row and keep the page gradient at 450px.
- Preserve GitHub Markdown normalization, image handling, thread grouping,
  notification reads, sharing, and existing action confirmations.

## Checks

- From `apps/web`, run `bun run test -- src/features/block-pr src/features/changes`.
- Run `just check` and `just check full` from the repository root.
- Extend existing test files; do not add test-only source dependencies.
- When browser checks are delegated to the user, keep the requested preview
  running and report browser/touch and connected-trace verification as skipped.

## Related

- Rules: `.agents/rules/web/`; architecture: `docs/architecture/frontend-features.md`.
- Walkthrough: `docs/agent-guide/pull-requests.md`.

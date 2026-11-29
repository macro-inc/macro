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
- `views/shared/pr-page-content.tsx`: shared page scroller, measured header-band fade, and sticky tabs.
- `views/pr-page-top-bar.tsx`: always-visible desktop title/actions and anchored Details.
- `views/pr-slim-bar.tsx`: desktop Slim bar D and the shared band tab row.
- `primitives/create-pr-page-layout.ts`: measured docking mode and saved Details preference.
- `views/shared/pr-page.docs.tsx`: isolated component-state examples in the UI gallery.
- `pr-checks-dialog.tsx`: checks-overlay state and desktop/touch switch; its views share grouped check rows and filters.
- `primitives/pr-merge-state.ts`: M2 blocker priority, viewer-role selection, and stored review metadata.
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
- Anchor floating Details to its toggle and keep its transient state separate from the docked Overview preference.
- Open title and View all checks actions in C1: content-fitted 640px dialog or MobileDrawer, fixed title/tabs, grouped state filters, and a scrolling body; keep Details checks pending-first and capped at five rows.
- Keep the normal top bar visible; use Slim bar D after the measured title/pill boundary, never directional hide/reveal.
- Use one page scroller and background for Overview and Changes; mark its content with panel Layer depth={1}, then raise nested surfaces relatively. Keep toolbars, file headers and the tree sticky against that scroller.
- Size title/actions with real DOM flex wrappers; desktop HeaderIsland returns a fragment and drops layout classes.
- Keep C1 check rows 36px on desktop and 44px in the sheet; keep filter icons static and row icons animated, fold Passed in All while checks fail or run, open the selected state group immediately, and keep skipped/neutral checks under Other without counting them as passes.
- Compose M2 from standard raised Card slots, Badge statuses, CheckStateIcon and existing Buttons; retain its canonical ambient shadow without outlines/rules. Inset checks with 6px gutters/radius inside Layer offset={1} on bg-surface. Preserve first-line lead/footer and hide unavailable data. Summarize nonempty completed checks without failures, including skipped/neutral runs; unfinished or failed checks retain the list.
- Prioritize draft, conflicts, failed checks, requested changes, pending reviews, then running checks; let unknown mergeability and zero checks pass when no known requirement blocks.
- Apply the page readiness guard to the header menu and Merge buttons, and recheck requirements, target, and account after confirmation; retain the legacy checks-only policy for other hosts.
- Use Trial D's 30px/44px rows, 20px avatars, adjacent fixed icon slot, translated accessible state labels, and right-side tooltip; sort by state then name and show observed approved/total progress.
- Confine status fades to the measured title/pills/tabs band and its opaque pinned strip; keep the top bar untinted and all content below opaque.
- Group PR sections with spacing, typography and surfaces, not structural borders; retain only control/pill, app panel, overlay and floating review-island outlines. Give each PR file one rounded borderless Layer-relative bg-surface container for its opaque sticky header and diff, preserving shared agent-session defaults through PR-only fileOffset. Raise nested suggestion/comment surfaces relative to their enclosing Layer.
- Reuse SidePanel.HeaderActionsOutlet, ShareTrigger, and SidePanel.Toggle in the standard right-aligned header group; keep titles/icons single-line and non-shrinking respectively.
- Keep full-size mounted Tabs with Changes totals at the left of desktop's 48px D strip, followed by an icon-sm scroll-to-top Button; show the available lifecycle action at the right. Hide strip metadata and merged/unavailable lifecycle actions, switch instantly, and respect reduced motion when scrolling.
- Use the accepted FE-66 Layer-depth-2 chip frame at 28px desktop/36px touch with 16px/20px icons and concentric insets; match GitHub label-pill height/text without overriding its dot positioning or internal padding, and show the pill copy icon only for copy-only branches.
- Keep Discussion collapsible and show an avatar/name/excerpt context line above hidden-bot replies; expand the full root as an indented quote without nesting rails.
- Keep Unified/Split visible with Split disabled below 802px, use grouped Dropdown controls at 400px, and let diff cards span their full container at every width.
- Opt PR file headers into whole-header collapse without intercepting nested actions; give folder rows one whole-row toggle and a passive trailing state caret, preserving shared defaults.
- Use unmodified CollapsibleSection spacing/carets and row-aligned inset variables, with neutral CountBadge section counts except Trial D's textual progress; keep only shared keyboard focus-visible styling on Tabs.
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

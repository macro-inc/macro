# Pull request detail

Owns the routed Reviews/standalone Overview and Changes page. Keep legacy
components unrouted and agent-session Changes behavior independent.

## Entry points

- `pr-page.tsx`: production adapter/host composition and desktop/mobile switch.
- `queries/pr-page-source.ts`, `data/pr-detail.ts`: normalized Soup detail and live reads.
- `context/`: typed page read/actions contracts; `primitives/`: reactive behavior.
- `views/shared/pr-timeline.tsx`: discussion and thread disclosures.
- `views/shared/pr-page.docs.tsx`: isolated gallery fixtures.

## Invariants

- Keep Soup authoritative for PR metadata, reviews and stored stacks; sourceContext supplies only linked identities and never gates or caches the stack.
- Keep REST writes pending and account/target-fenced, with accepted-operation recovery; confirmed records arrive through soupUpdates, never optimistic writes or PR-record refetches.
- Open stored stack IDs directly, with cached-only provider fallback; never use the unbounded by-source lookup, and fence completion by account/page/intent/lifetime.
- Keep synthetic fixtures in gallery previews and tests only; never select routed data/actions through URLs or session storage, and expose absent backend capabilities as unavailable rather than fake writes.
- Measure against the PR pane, preserve the app shell, and retain one page scroller; use shared Pager/dock ownership and host-provided list-return callbacks on phones.
- Reuse ScrollArea Root/Viewport/Scrollbar: native refs, events and sticky children belong to Viewport; keep MobileDrawer.ScrollBody as its phone `as` part.
- Pass sticky layout owners through refs; never discover them through feature DOM selectors or infer sticking from a strip threshold.
- Keep thread choices at PrPageProvider by account/page/canonical root across filtering/remounts; default outdated closed and others open, with one condition for a future real resolved flag.
- Keep file anchors first in the expanded thread body and show localized reply counts only for closed threads with replies; follow the walkthrough's header layout, not the retained legacy renderer.
- Prefer current then original comment anchors, respect known diff sides and reject ambiguous hunks; reuse shared captured excerpts and DiffExcerpt instead of fetching another patch.
- Render GitHub bodies through normalizeGithubMarkdown and StaticMarkdown; validate saved destinations with getAllowedHttpUrl.

## Checks

From `apps/web`, run `bun run test src/features/block-pr src/features/changes`
and `bun run check`; from root, run `just check` and `just check full`.
Extend existing tests only. Retained browser fixtures cover legacy Markdown and
sliding Changes, not the redesigned tabbed page. If browser checks are delegated,
keep the preview running and report browser/touch and connected traces skipped.

## Guides

- [PR walkthrough](../../../../../docs/agent-guide/pull-requests.md): layouts, states and interactions.

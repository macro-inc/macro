# Pull request detail

Owns the routed Reviews/standalone Overview and Changes page. Keep legacy
components unrouted and agent-session Changes behavior independent.

## Start here

- `pr-page.tsx`: host composition and device switch;
  `queries/pr-page-source.ts`, `data/pr-detail.ts`: Soup detail, live reads.
- `views/shared/pr-timeline.tsx`: discussion and review threads, virtualized
  against the page scroller.
- `views/shared/pr-page.docs.tsx`: isolated gallery fixtures.

## Invariants

- Soup is authoritative for PR metadata, reviews, and stored stacks; `sourceContext` supplies only linked identities and never gates or caches the stack.
- REST writes stay pending and account/target-fenced, with accepted-operation recovery; confirmed records arrive through `soupUpdates`, never optimistic writes or PR-record refetches.
- Open stored stack IDs directly, with cached-only provider fallback; never use the unbounded by-source lookup.
- Fence completion by account, page, intent, and lifetime.
- Synthetic fixtures stay in the gallery and tests: never switch routed data or actions through URLs or storage, or fake absent backend capabilities.
- Measure against the PR pane, keep the app shell, and keep one page scroller; on phones use shared Pager/dock ownership and host-provided list-return callbacks.
- Reuse ScrollArea Root/Viewport/Scrollbar: native refs, events, and sticky children belong to Viewport; `MobileDrawer.ScrollBody` is its phone `as`.
- Pass sticky layout owners through refs; never find them with feature DOM selectors or infer sticking from a strip threshold.
- Render review threads fully expanded, outdated comments included; keep passive one-line metadata and file anchors above content.
- Timeline entries mount only near the viewport (pressed or focused ones stay); state that must outlive an entry lives in the page model.
- The timeline places a captured excerpt between the author header and the comment body, and owns the fallback file pill.
- Prefer current then original comment anchors, respect known diff sides, and reject ambiguous hunks; reuse captured excerpts and `DiffExcerpt` instead of fetching another patch.
- Render GitHub bodies through `normalizeGithubMarkdown` and `StaticMarkdown` in `PrMarkdownContext`; validate saved destinations with `getAllowedHttpUrl`.

## Checks

From `apps/web`: `bun run test src/features/block-pr src/features/changes`.
`tests/functional/pr-page-large.spec.ts` (`just test-functional`) covers
timeline virtualization on a large pull request.

Walkthrough: [pull requests](../../../../../docs/agent-guide/pull-requests.md).

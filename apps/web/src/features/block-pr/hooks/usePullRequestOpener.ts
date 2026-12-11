import {
  type PaneId,
  type SplitLocation,
  useOptionalSplitRouter,
} from '@app/lib/split-router';
import {
  type GithubPullRequestOpenTarget,
  githubExternalUrl,
  githubPullRequestOpenTarget,
  openGithubPullRequestsOnGithub,
} from '@app/preferences/github-pull-request-open';
import { paneRoute } from '@app/routes/app-route';
import { globalSplitManager } from '@app/signal/splitLayout';
import { SplitPanelContext } from '@components/app/split-layout/context';
import type {
  ReferredFrom,
  SplitId,
} from '@components/app/split-layout/layoutManager';
import { consumeSplitBelowIntent } from '@components/app/split-layout/split-below-intent';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';
import {
  captureElementScrollAnchor,
  holdScrollAnchor,
} from '@core/util/scrollAnchor';
import { openExternalUrl } from '@core/util/url';
import {
  fetchPullRequestByGithubKey,
  fetchPullRequestById,
  pullRequestLookupIsDue,
  readCachedPullRequest,
} from '@queries/storage/pr-mention';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { useContext } from 'solid-js';
import { pullRequestGithubUrl } from '../util/pr-github-url';
import { parseGithubPrUrl, toGithubKey } from '../util/prKey';

/** `prDetailRoute`'s id, without importing the route table. */
const PR_DETAIL_ROUTE_ID = 'pr-detail';

/** A pull request item, as much of it as the surface already has. */
export type PullRequestTarget = {
  /** The synced record, when the surface's own query already read it. */
  entity?: ForeignEntity;
  /** Macro's id for the pull request, when known without the record. */
  id?: string;
  /** Its GitHub address: the fallback, and the lookup key without an id. */
  url?: string;
};

export type PullRequestDestination =
  | { kind: 'app'; id: string }
  | { kind: 'github'; url: string }
  | { kind: 'none' };

/**
 * Where a pull request item opens. `known` is what a lookup settled to: the
 * record (synced and readable: its PR view), `null` (not synced, or not
 * readable by this viewer: GitHub), or `undefined` while none has settled.
 * An unsettled item never waits on the network, which would cost the click
 * its gesture on the web: a known Macro id opens its PR view (which shows
 * its own no-access state), and a bare link opens on GitHub. Explicit
 * "Open on GitHub" actions don't come here.
 */
export function pullRequestDestination(
  target: Pick<PullRequestTarget, 'id' | 'url'>,
  known: ForeignEntity | null | undefined,
  openTarget: GithubPullRequestOpenTarget = 'macro'
): PullRequestDestination {
  if (openTarget === 'github') {
    const externalUrl =
      githubExternalUrl(target.url) ??
      githubExternalUrl(pullRequestGithubUrl(known ?? undefined));
    if (externalUrl) return { kind: 'github', url: externalUrl };
  }
  if (known) return { kind: 'app', id: known.id };
  if (known === undefined && target.id) return { kind: 'app', id: target.id };
  // openExternalUrl refuses any scheme it can't open safely.
  if (target.url) return { kind: 'github', url: target.url };
  // Nothing to fall back to: the id is still Macro's best destination.
  return target.id ? { kind: 'app', id: target.id } : { kind: 'none' };
}

function lookup(target: PullRequestTarget) {
  const reference = target.url ? parseGithubPrUrl(target.url) : null;
  return {
    id: target.id,
    githubKey: reference ? toGithubKey(reference) : undefined,
  };
}

async function fetchReadable(
  target: PullRequestTarget
): Promise<ForeignEntity | null> {
  const { id, githubKey } = lookup(target);
  if (id) return fetchPullRequestById(id);
  if (githubKey) return fetchPullRequestByGithubKey(githubKey);
  return null;
}

/**
 * Where an in-app open lands, as `openWithSplit` decides it: phones push a
 * page (`pane`); Shift+Option opens below the source split where one fits
 * there; a new split opens at the end where one fits; touch and a full
 * layout open in place (`here`).
 */
function splitPlacement(
  newSplit: boolean,
  source: SplitId | undefined
): 'pane' | 'below' | 'beside' | 'here' {
  if (!source || isNativeMobilePlatform()) return 'pane';
  if (!newSplit || isTouchDevice()) return 'here';
  const manager = globalSplitManager();
  if (consumeSplitBelowIntent() && manager?.canSplit(source, 'below'))
    return 'below';
  return (manager?.canAppendSplit() ?? true) ? 'beside' : 'here';
}

export type OpenPullRequestOptions = {
  /** Open beside the current split; defaults to a mention's rule (Shift, or any click). */
  newSplit?: boolean;
  referredFrom?: ReferredFrom;
};

/**
 * The one way a pull request item opens, so mentions, attachments, agent
 * chips and cards, session rows, notification chips and the Changes pane
 * agree: its PR view when Macro has synced it and this viewer can read it,
 * otherwise GitHub. The PR view opens through the split router, as other
 * entities do: in place or beside (Shift) by the surface's rule, and in a
 * new desktop tab on Cmd or Ctrl, which the router's tab middleware reads
 * from the click. The decision is synchronous; `prefetch` on hover or focus
 * settles the lookup before the click, and a click the lookup could not
 * settle refreshes it for the next one.
 */
export function usePullRequestOpener() {
  const router = useOptionalSplitRouter();
  const panel = useContext(SplitPanelContext);

  // The PR view's route; the app's middleware hosts it in the Reviews shell.
  const location = (id: string): SplitLocation => ({
    route: paneRoute({
      id: PR_DETAIL_ROUTE_ID,
      params: { foreignEntityId: id },
    }),
  });

  const preload = (id: string) => {
    if (!router) return;
    const target = location(id);
    try {
      fireAndForget(router.preload(target), 'pull-request-preload');
    } catch {
      // Speculative: the open itself reports a destination it can't route.
    }
  };

  /** Settle (or refresh, once stale) the lookup; warm the PR view it finds. */
  const refresh = (target: PullRequestTarget) => {
    if (!pullRequestLookupIsDue(lookup(target))) return;
    const warm = async () => {
      const readable = await fetchReadable(target);
      if (readable) preload(readable.id);
    };
    fireAndForget(warm(), 'pull-request-lookup');
  };

  /**
   * The split this item sits in, else the active split: a sidebar row, or
   * a popover split, which can't be navigated. Read from the split panel,
   * not the router's pane scope, which outside a split's own outlet is the
   * first pane rather than the active one.
   */
  const sourceSplit = () => {
    const own = panel?.handle;
    return own && !own.isPopover() ? own : globalSplitManager()?.activeSplit();
  };

  const openInApp = (
    id: string,
    newSplit: boolean,
    referredFrom: ReferredFrom | undefined
  ): boolean => {
    if (!router) return false;
    const target = { location: location(id) };
    const split = sourceSplit();
    // A split's id is its router pane's id.
    const source = split ? (split.id as string as PaneId) : undefined;
    const options = { meta: { referredFrom: referredFrom ?? null } };
    const where = splitPlacement(newSplit, split?.id);
    if (where === 'here' && source) {
      // In place: the split shows the PR and takes the focus, as before.
      split?.activate();
      fireAndForget(
        router.navigatePane(source, target, options),
        'pull-request-open'
      );
      return true;
    }
    // A new split narrows this one; keep what was clicked in view.
    const anchor =
      where === 'beside' || where === 'below'
        ? captureElementScrollAnchor(panel?.pointerTarget?.())
        : undefined;
    // `direct` says the room below was checked here.
    const intent =
      where === 'below' && source
        ? { direct: true, split: { pane: source, side: 'below' as const } }
        : undefined;
    fireAndForget(
      router.open(
        target,
        { newPane: true, source, ...(intent && { intent }) },
        options
      ),
      'pull-request-open'
    );
    if (anchor) holdScrollAnchor(anchor.scroller, anchor.anchor);
    return true;
  };

  const open = (
    target: PullRequestTarget,
    event?: MouseEvent | KeyboardEvent | null,
    options?: OpenPullRequestOptions
  ) => {
    const openTarget = githubPullRequestOpenTarget();
    const known = target.entity ?? readCachedPullRequest(lookup(target));
    const destination = pullRequestDestination(target, known, openTarget);
    if (!known && !(openTarget === 'github' && destination.kind === 'github')) {
      refresh(target);
    }
    if (destination.kind === 'app') {
      const newSplit =
        options?.newSplit ??
        openInNewSplitForMention(event?.shiftKey, event != null);
      if (openInApp(destination.id, newSplit, options?.referredFrom)) return;
    }
    // Not synced or not readable, user prefers GitHub, or no router to open it in: GitHub.
    const url =
      destination.kind === 'github'
        ? destination.url
        : (target.url ?? pullRequestGithubUrl(target.entity));
    if (url) openExternalUrl(url);
  };

  /** Warm the lookup (and the PR view, once known) on navigation intent. */
  const prefetch = (target: PullRequestTarget) => {
    if (openGithubPullRequestsOnGithub() && githubExternalUrl(target.url)) {
      return;
    }
    const known = target.entity ?? readCachedPullRequest(lookup(target));
    if (known) {
      if (!openGithubPullRequestsOnGithub()) preload(known.id);
    } else {
      refresh(target);
    }
  };

  return { open, prefetch };
}

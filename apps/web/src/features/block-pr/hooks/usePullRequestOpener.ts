import { useSplitLayout } from '@components/app/split-layout/layout';
import type { ReferredFrom } from '@components/app/split-layout/layoutManager';
import { fireAndForget } from '@core/util/fireAndForget';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';
import { openExternalUrl } from '@core/util/url';
import {
  fetchPullRequestByGithubKey,
  fetchPullRequestById,
  pullRequestLookupIsDue,
  readCachedPullRequest,
} from '@queries/storage/pr-mention';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { pullRequestGithubUrl } from '../util/pr-github-url';
import { parseGithubPrUrl, toGithubKey } from '../util/prKey';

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
  known: ForeignEntity | null | undefined
): PullRequestDestination {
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

export type OpenPullRequestOptions = {
  /** Open beside the current split; defaults to a mention's rule (Shift, or any click). */
  newSplit?: boolean;
  referredFrom?: ReferredFrom;
};

/**
 * The one way a pull request item opens, so mentions, attachments, agent
 * chips and cards, session rows, notification chips and the Changes pane
 * agree: its PR view when Macro has synced it and this viewer can read it,
 * otherwise GitHub. Cmd, Ctrl and Alt go to GitHub; Shift opens beside.
 * The decision is synchronous; `prefetch` on hover or focus settles the
 * lookup before the click, and a click the lookup could not settle
 * refreshes it for the next one.
 */
export function usePullRequestOpener() {
  const { openWithSplit, preloadContent } = useSplitLayout();

  /** Settle (or refresh, once stale) the lookup; warm the PR view it finds. */
  const refresh = (target: PullRequestTarget) => {
    if (!pullRequestLookupIsDue(lookup(target))) return;
    const warm = async () => {
      const readable = await fetchReadable(target);
      if (readable) preloadContent({ type: 'pr', id: readable.id });
    };
    fireAndForget(warm(), 'pull-request-lookup');
  };

  const open = (
    target: PullRequestTarget,
    event?: MouseEvent | KeyboardEvent | null,
    options?: OpenPullRequestOptions
  ) => {
    // Cmd, Ctrl and Alt go to the pull request on GitHub, on every surface.
    if (event && (event.metaKey || event.ctrlKey || event.altKey)) {
      const url = target.url ?? pullRequestGithubUrl(target.entity);
      if (url) {
        openExternalUrl(url);
        return;
      }
    }
    const known = target.entity ?? readCachedPullRequest(lookup(target));
    if (!known) refresh(target);
    const destination = pullRequestDestination(target, known);
    if (destination.kind === 'github') {
      openExternalUrl(destination.url);
      return;
    }
    if (destination.kind !== 'app') return;
    openWithSplit(
      { type: 'pr', id: destination.id },
      {
        preferNewSplit:
          options?.newSplit ??
          openInNewSplitForMention(event?.shiftKey, event != null),
        referredFrom: options?.referredFrom,
      }
    );
  };

  /** Warm the lookup (and the PR view, once known) on navigation intent. */
  const prefetch = (target: PullRequestTarget) => {
    const known = target.entity ?? readCachedPullRequest(lookup(target));
    if (known) preloadContent({ type: 'pr', id: known.id });
    else refresh(target);
  };

  return { open, prefetch };
}

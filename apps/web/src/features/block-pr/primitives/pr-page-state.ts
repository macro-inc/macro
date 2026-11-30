import { DEV_MODE_ENV } from '@core/constant/featureFlags';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import type {
  PrPageComment,
  PrPageReviewer,
} from '../context/pr-page-read-model';
import { checkOutcome, orderChecks, summarizeChecks } from '../data/checks';

export type PrStatusBand =
  | 'open'
  | 'changes-requested'
  | 'checks-failing'
  | 'draft'
  | 'merged'
  | 'closed';

export function prLifecycleStatus(
  input: { status?: string | null; draft?: boolean | null } = {}
): 'open' | 'draft' | 'merged' | 'closed' {
  if (input.status === 'merged' || input.status === 'closed')
    return input.status;
  return input.draft ? 'draft' : 'open';
}

/** Lifecycle overrides tints; requested changes outrank failing checks. */
export function prStatusBand(input: {
  status?: string | null;
  draft?: boolean | null;
  checks?: GithubPullRequestCheckRun[] | null;
  reviewers?: readonly PrPageReviewer[];
}): PrStatusBand {
  const lifecycle = prLifecycleStatus(input);
  if (lifecycle !== 'open') return lifecycle;
  if (
    input.reviewers?.some((reviewer) => reviewer.state === 'changes_requested')
  ) {
    return 'changes-requested';
  }
  if (summarizeChecks(input.checks ?? []).failed > 0) return 'checks-failing';
  return 'open';
}

export const PR_HEADER_FALLBACK_HEIGHT = 86;
/** The strip follows title/pill geometry, not scroll direction or top-bar visibility. */
export function prSlimBarVisible(
  scrollTop: number,
  titlePillsHeight = PR_HEADER_FALLBACK_HEIGHT
): boolean {
  const threshold =
    titlePillsHeight > 0 ? titlePillsHeight : PR_HEADER_FALLBACK_HEIGHT;
  return scrollTop >= threshold;
}

/** Step-2 semantic peaks shared by desktop B and phone D gradients. */
export function prStatusTint(state: PrStatusBand) {
  if (state === 'open') {
    return {
      '--tint': 'var(--color-success)',
      '--peak-dark': '22%',
      '--peak-light': '24%',
    };
  }
  if (state === 'merged') {
    return {
      '--tint': 'var(--color-note)',
      '--peak-dark': '23%',
      '--peak-light': '21%',
    };
  }
  if (state === 'draft') {
    return {
      '--tint': 'var(--color-ink-muted)',
      '--peak-dark': '17%',
      '--peak-light': '15%',
    };
  }
  return {
    '--tint': 'var(--color-failure)',
    '--peak-dark': '24%',
    '--peak-light': '21%',
  };
}

/** Unknown mergeability does not block; known requirements and action permissions still do. */
export function prPageReadyToMerge(input: {
  status?: string | null;
  draft?: boolean | null;
  mergeState?: 'mergeable' | 'conflicting' | 'unknown';
  checks?: GithubPullRequestCheckRun[] | null;
  reviewers?: readonly PrPageReviewer[];
  requiredApprovals?: number;
}): boolean {
  if (input.status !== 'open' || input.draft !== false) return false;
  if (input.mergeState === 'conflicting') return false;
  if (
    input.reviewers?.some(
      (reviewer) =>
        reviewer.state === 'requested' || reviewer.state === 'changes_requested'
    )
  )
    return false;
  if (input.requiredApprovals !== undefined) {
    const approvals =
      input.reviewers?.filter((reviewer) => reviewer.state === 'approved')
        .length ?? 0;
    if (approvals < input.requiredApprovals) return false;
  }
  const checks = summarizeChecks(input.checks ?? []);
  return checks.failed === 0 && checks.pending === 0;
}

/** Only stored review comments with a file path count. */
export function prFileCommentCounts(
  comments: readonly PrPageComment[]
): Record<string, number> {
  const counts = new Map<string, number>();
  for (const comment of comments) {
    if (comment.source !== 'review_comment' || !comment.path) continue;
    counts.set(comment.path, (counts.get(comment.path) ?? 0) + 1);
  }
  return Object.fromEntries(counts);
}

/** Extract one fenced GitHub suggestion while preserving text outside the fence. */
export function parsePrSuggestion(
  body: string
): { before: string; suggestion: string; after: string } | undefined {
  const match = /(?:^|\n)```suggestion[^\n]*\n([\s\S]*?)\n```(?=\n|$)/.exec(
    body
  );
  if (!match || match.index === undefined) return undefined;
  return {
    before: body.slice(0, match.index).trim(),
    suggestion: match[1],
    after: body.slice(match.index + match[0].length).trim(),
  };
}

/** Lead with pending checks and keep the initial list short without hiding completed checks entirely. */
export function prVisibleChecks(
  checks: GithubPullRequestCheckRun[],
  expanded: boolean,
  collapsedCount = 5
): GithubPullRequestCheckRun[] {
  const ordered = orderChecks(checks);
  const pending = ordered.filter((check) => checkOutcome(check) === 'pending');
  const all = [
    ...pending,
    ...ordered.filter((check) => checkOutcome(check) !== 'pending'),
  ];
  return expanded ? all : all.slice(0, collapsedCount);
}

export type PrListDensity = 'compact' | 'touch';
export function prRowHeight(density: PrListDensity): number {
  return density === 'touch' ? 44 : 30;
}

/** Production never reads the URL or storage. Browser APIs can be disabled. */
export function prSamplesEnabled(
  options: {
    devMode?: boolean;
    localVite?: boolean;
    search?: string;
    storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
  } = {}
): boolean {
  if (
    !(options.devMode ?? DEV_MODE_ENV) &&
    !(options.localVite ?? Boolean(import.meta.hot))
  )
    return false;
  let search = '';
  try {
    search =
      options.search ??
      (typeof location === 'undefined' ? '' : location.search);
  } catch {
    return false;
  }
  const value = new URLSearchParams(search).get('pr-samples');
  try {
    const storage =
      options.storage ??
      (typeof sessionStorage === 'undefined' ? undefined : sessionStorage);
    if (value === '1') {
      storage?.setItem('pr-samples', '1');
      return true;
    }
    if (value === '0') {
      storage?.removeItem('pr-samples');
      return false;
    }
    return storage?.getItem('pr-samples') === '1';
  } catch {
    // An explicit URL choice still works when storage is restricted.
    return value === '1';
  }
}

/** The desktop review island belongs to a populated Changes tab. */
export function prReviewIslandVisible(
  changesVisible: boolean,
  fileCount: number
): boolean {
  return changesVisible && fileCount > 0;
}

/** Adjacent file in capture order; an unset active file starts at the first file. */
export function prAdjacentFile(
  paths: readonly string[],
  current: string | undefined,
  direction: -1 | 1
): string | undefined {
  const index = current === undefined ? -1 : paths.indexOf(current);
  return paths[index + direction];
}
/** Jump only to an unviewed neighbor; the ends never wrap. */
export function prAdjacentUnviewedFile(
  paths: readonly string[],
  viewed: readonly string[],
  current: string | undefined,
  direction: -1 | 1
): string | undefined {
  const index = current === undefined ? -1 : paths.indexOf(current);
  if (direction < 0) {
    if (index <= 0) return undefined;
    return paths
      .slice(0, index)
      .reverse()
      .find((path) => !viewed.includes(path));
  }
  return paths.slice(index + 1).find((path) => !viewed.includes(path));
}

/** Do not invent a side or current line for legacy and outdated file comments. */
export function prCommentHasInlineAnchor(
  comment: PrPageComment
): comment is PrPageComment & {
  path: string;
  line: number;
  diffSide: 'additions' | 'deletions';
} {
  return (
    comment.source === 'review_comment' &&
    Boolean(comment.path) &&
    comment.line != null &&
    (comment.diffSide === 'additions' || comment.diffSide === 'deletions')
  );
}

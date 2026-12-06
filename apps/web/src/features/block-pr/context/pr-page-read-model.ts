import type { ChangesSource } from '@app/features/changes/context/changes-context';
import type { GithubPullRequestWithDetails } from '@queries/storage/github-pull-requests';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import type {
  GithubPullRequestComment,
  GithubPullRequestReview,
  GithubPullRequestUser,
} from '@service-storage/generated/schemas';
import type { ChecksSummary } from '../data/checks';
import type { PrLinks } from '../data/pr-links';
import type { TimelineEntry } from '../data/timeline';
import type { PrRef } from '../util/prKey';

export type PrPageLineAnchor = {
  path: string;
  line: number;
  diffSide: 'additions' | 'deletions';
  startLine?: number;
  startSide?: 'additions' | 'deletions';
};

/** Stored review state plus local draft anchors unavailable in legacy comments. */
export type PrPageComment = GithubPullRequestComment & {
  /** Stub: captured legacy comments omit the diff side; sample drafts retain it. */
  diffSide?: PrPageLineAnchor['diffSide'];
  startLine?: number;
  startSide?: PrPageLineAnchor['startSide'];
};

/** Combined requested and submitted reviewers projected from Soup metadata. */
export type PrPageReviewer = {
  githubUserId: string;
  login?: string | null;
  state: GithubPullRequestReview['state'] | 'requested';
  submittedAt?: string | null;
};

/** One read snapshot; absent provider context never implies a negative answer. */
export type PrPageReadModel = {
  /** Live: stored PR identity and enrichment. */
  id: string;
  prRef: PrRef;
  pullRequest: GithubPullRequestWithDetails;
  /** Live: head branch when stored. */
  headBranch?: string;
  /** Live: stored opening, branch, author and review metadata. */
  githubCreatedAt?: string | null;
  baseBranch?: string;
  defaultBranch?: string;
  baseIsDefault?: boolean;
  authorGithubUserId?: string | null;
  reviewers?: PrPageReviewer[];
  requestedReviewers?: GithubPullRequestUser[];
  assignees?: GithubPullRequestUser[];
  linkedMacroUsers?: Record<string, string>;
  mergeState?: 'mergeable' | 'conflicting' | 'unknown';
  /** Live: viewer-authenticated repository methods, auto-merge and queue state. */
  mergeOptions?: GithubPullRequestMergeOptions;
  /** Live when a linked identity identifies the PR author. */
  viewerIsAuthor?: boolean;
  /** Live when linked identities identify the signed-in GitHub user. */
  viewerGithubUserId?: string;
  /** Known requested-reviewer association under the linked viewer identity. */
  viewerIsReviewer?: boolean;
  /** Stub: branch-protection approval requirements are not stored. */
  requiredApprovals?: number;
  /** Stub: GitHub mergeability does not include the conflicting paths. */
  conflictingFiles?: readonly string[];
  /** Live: derived from GitHub auto-merge or merge-queue membership. */
  mergeWhenReady?: boolean;
  /** Live: checks and conversation, including comments' optional review state. */
  checks: ChecksSummary;
  comments: PrPageComment[];
  timeline: TimelineEntry[];
  /** Live: sessions, tasks, companies and priority. Absent while links load. */
  links?: PrLinks;
  /** Stored: sync-owned stack, with source-visible record IDs hydrated by Soup. */
  stack?: {
    id?: string;
    source?: 'provider_native' | 'derived';
    position: number;
    total: number;
    items: readonly {
      id: string;
      providerId?: string;
      macroPrId?: string | null;
      url?: string;
      title: string;
      status: 'open' | 'draft' | 'merged' | 'closed';
      number?: number;
    }[];
  };
  pushes: readonly { id: string; createdAt: string; label: string }[];
  commitStatuses: readonly [];
  requiredChecks?: readonly string[];
  /** Stub: viewed-file state does not exist. */
  viewedFiles?: readonly string[];
  /** Stub: pending review comments do not exist in live data. */
  pendingComments: readonly PrPageComment[];
  /** Live: existing ChangesSource, kept lazy by its own patch accessor. */
  changes: ChangesSource;
};

import type { FileDiffMetadata } from '@pierre/diffs';
import type {
  PrPageComment,
  PrPageLineAnchor,
  PrPageReadModel,
} from '../context/pr-page-read-model';
import { buildTimeline, type TimelineEntry } from '../data/timeline';
import { isGithubBotLogin } from '../util/githubMarkdown';
import { prCommentHasInlineAnchor } from './pr-page-state';

export type PrPageTimelineComment = {
  kind: 'comment';
  key: string;
  ts: number;
  comment: PrPageComment;
  replies: PrPageComment[];
  replyTo?: PrPageComment;
};

type PrPageTimelineReview = {
  kind: 'review';
  key: string;
  ts: number;
  review: PrPageComment;
  threads: PrPageTimelineComment[];
};

export type PrPageTimelineItem =
  | PrPageTimelineComment
  | PrPageTimelineReview
  | { kind: 'push'; key: string; ts: number; label: string; createdAt: string };

/** Keep independent GitHub id namespaces and optional bodyless review events intact. */
export function prPageTimeline(
  comments: readonly PrPageComment[],
  hideBots = false
) {
  const visible = comments.filter(
    (comment) => !hideBots || !isGithubBotLogin(comment.authorLogin)
  );
  return buildTimeline(visible, []);
}

export function prPageTimelineFeed(
  comments: readonly PrPageComment[],
  pushes: PrPageReadModel['pushes'],
  hideBots = false
): PrPageTimelineItem[] {
  const commentsFeed = prPageTimeline(comments).flatMap<PrPageTimelineComment>(
    (entry) => {
      if (entry.kind !== 'github-comment') return [];
      if (hideBots && isGithubBotLogin(entry.item.authorLogin)) {
        return entry.replies
          .filter((reply) => !isGithubBotLogin(reply.authorLogin))
          .map((reply) => {
            const timestamp = Date.parse(reply.createdAt ?? '');
            return {
              kind: 'comment',
              key: `comment:${reply.source}:${reply.id}`,
              ts: Number.isFinite(timestamp) ? timestamp : entry.ts,
              comment: reply,
              replies: [],
              replyTo: entry.item,
            };
          });
      }
      return [
        {
          kind: 'comment',
          key: `comment:${entry.item.source}:${entry.item.id}`,
          ts: entry.ts,
          comment: entry.item,
          replies: entry.replies.filter(
            (reply) => !hideBots || !isGithubBotLogin(reply.authorLogin)
          ),
        },
      ];
    }
  );
  // A review owns whole inline threads, never individual replies. Hidden or
  // empty-commented reviews leave those same threads at timeline level.
  const reviews = new Map<number, PrPageTimelineReview>();
  for (const entry of commentsFeed) {
    if (entry.comment.source !== 'review') continue;
    reviews.set(entry.comment.id, {
      kind: 'review',
      key: entry.key,
      ts: entry.ts,
      review: entry.comment,
      threads: [],
    });
  }
  const entries: PrPageTimelineItem[] = [];
  commentsFeed.sort((a, b) => a.ts - b.ts);
  for (const entry of commentsFeed) {
    if (entry.comment.source === 'review') {
      const review = reviews.get(entry.comment.id);
      if (review) entries.push(review);
      continue;
    }
    const comment = entry.replyTo ?? entry.comment;
    const review =
      comment.source === 'review_comment' && comment.pullRequestReviewId != null
        ? reviews.get(comment.pullRequestReviewId)
        : undefined;
    if (review) review.threads.push(entry);
    else entries.push(entry);
  }
  for (const push of pushes) {
    const timestamp = Date.parse(push.createdAt);
    entries.push({
      kind: 'push',
      key: `push:${push.id}`,
      ts: Number.isFinite(timestamp) ? timestamp : 0,
      label: push.label,
      createdAt: push.createdAt,
    });
  }
  return entries.sort((a, b) => a.ts - b.ts);
}

export type PrPageDiffThread = {
  comment: PrPageComment & PrPageLineAnchor;
  replies: PrPageComment[];
  pending: boolean;
};

export function prPageDiffThreads(
  entries: readonly TimelineEntry[],
  pending: readonly PrPageComment[]
): PrPageDiffThread[] {
  const threads: PrPageDiffThread[] = [];
  for (const entry of entries) {
    if (
      entry.kind !== 'github-comment' ||
      !prCommentHasInlineAnchor(entry.item)
    )
      continue;
    threads.push({
      comment: entry.item,
      replies: entry.replies,
      pending: false,
    });
  }
  for (const comment of pending) {
    if (prCommentHasInlineAnchor(comment))
      threads.push({ comment, replies: [], pending: true });
  }
  return threads;
}

/** An inline thread needs its endpoint row on the captured side of a rendered hunk. */
export function prPageThreadHasRenderedRow(
  comment: PrPageComment,
  diff?: FileDiffMetadata
): boolean {
  if (!diff || !prCommentHasInlineAnchor(comment)) return false;
  return diff.hunks.some((hunk) => {
    const start =
      comment.diffSide === 'additions'
        ? hunk.additionStart
        : hunk.deletionStart;
    const count =
      comment.diffSide === 'additions'
        ? hunk.additionCount
        : hunk.deletionCount;
    return comment.line >= start && comment.line < start + count;
  });
}

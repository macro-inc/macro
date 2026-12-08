import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { prPageTimeline } from '../../primitives/pr-page-timeline';
import { SamplePreview } from './pr-page-preview';
import { PrTimeline } from './pr-timeline';

// #region demo:timeline
export function PrTimelinePreview() {
  return (
    <SamplePreview
      change={(page) => {
        const comments: PrPageReadModel['comments'] = [
          ...page.comments,
          ...(
            ['approved', 'changes_requested', 'commented', 'dismissed'] as const
          ).map((reviewState, index) => ({
            id: 40 + index,
            source: 'review' as const,
            authorLogin: `reviewer-${index}`,
            authorId: 140 + index,
            body: reviewState === 'changes_requested' ? 'Review summary' : '',
            reviewState,
            createdAt: `2026-01-03T0${index}:00:00Z`,
          })),
          ...[40, 41, 42].map((pullRequestReviewId, index) => ({
            id: 60 + index,
            source: 'review_comment' as const,
            pullRequestReviewId,
            body: 'Inline review thread',
            path: 'src/example.ts',
            line: 2,
            authorLogin: 'example-reviewer',
            createdAt: '2026-01-02T00:00:00Z',
          })),
          {
            id: 50,
            source: 'issue_comment',
            authorLogin: 'build-bot[bot]',
            authorId: 150,
            body: 'Automated review context for the follow-up.',
            createdAt: '2026-01-04T00:00:00Z',
          },
          {
            id: 51,
            source: 'issue_comment',
            authorLogin: 'example-user',
            authorId: 101,
            body: 'Reply to the automated review context.',
            inReplyToId: 50,
            createdAt: '2026-01-04T01:00:00Z',
          },
        ];
        return { ...page, comments, timeline: prPageTimeline(comments) };
      }}
    >
      {(page) => (
        <div class="w-full max-w-2xl">
          <PrTimeline page={page()} onFile={() => undefined} />
        </div>
      )}
    </SamplePreview>
  );
}
// #endregion

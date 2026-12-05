import { parsePatch } from '@app/components/diff-view/model/patch';
import type {
  DiscussionComment,
  DiscussionThread,
} from '@core/comments/discussion';
import type { GithubPullRequestComment } from '@service-storage/generated/schemas';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { PrPageComment } from '../context/pr-page-read-model';
import { createPrThreadDisclosure } from '../primitives/create-pr-thread-disclosure';
import { prCommentDiffContext } from '../primitives/pr-comment-diff';
import {
  prPageThreadHasRenderedRow,
  prPageTimeline,
  prPageTimelineFeed,
} from '../primitives/pr-page-timeline';
import { buildTimeline, type TimelineEntry } from './timeline';

/** ISO timestamp at the given minute of a fixed hour. */
function at(minute: number): string {
  return `2026-08-01T10:${String(minute).padStart(2, '0')}:00Z`;
}

function comment(
  id: number,
  overrides: Partial<GithubPullRequestComment> = {}
): GithubPullRequestComment {
  return {
    id,
    body: `Comment ${id}`,
    source: 'issue_comment',
    authorLogin: 'octocat',
    createdAt: at(0),
    ...overrides,
  };
}

function reviewComment(
  id: number,
  minute: number,
  overrides: Partial<PrPageComment> = {}
): PrPageComment {
  return {
    ...comment(id),
    source: 'review_comment',
    createdAt: at(minute),
    ...overrides,
  };
}

function macroThread(id: string, createdAt: string): DiscussionThread {
  const first: DiscussionComment = {
    id: `${id}-c1`,
    threadId: id,
    authorId: 'user-1',
    text: 'Macro comment',
    createdAt,
    updatedAt: createdAt,
    deletedAt: null,
  };
  return { id, resolved: false, comments: [first] };
}

function githubEntries(entries: TimelineEntry[]) {
  return entries.filter((entry) => entry.kind === 'github-comment');
}

describe('buildTimeline', () => {
  it('keeps unrelated comments as standalone entries in timestamp order', () => {
    const entries = buildTimeline(
      [comment(2, { createdAt: at(5) }), comment(1, { createdAt: at(1) })],
      []
    );

    expect(
      entries.map((entry) => entry.kind === 'github-comment' && entry.item.id)
    ).toEqual([1, 2]);
    expect(githubEntries(entries).map((entry) => entry.replies)).toEqual([
      [],
      [],
    ]);
  });

  it('groups review-comment replies under their thread root, oldest first', () => {
    const entries = buildTimeline(
      [
        reviewComment(1, 0),
        reviewComment(3, 2, { inReplyToId: 1 }),
        reviewComment(2, 1, { inReplyToId: 1 }),
        comment(4, { createdAt: at(3) }),
      ],
      []
    );

    expect(entries).toHaveLength(2);
    const [thread, standalone] = githubEntries(entries);
    expect(thread?.item.id).toBe(1);
    expect(thread?.replies.map((reply) => reply.id)).toEqual([2, 3]);
    expect(standalone?.item.id).toBe(4);
    expect(standalone?.replies).toEqual([]);
  });

  it('sorts a thread by its root timestamp, not its latest reply', () => {
    const entries = buildTimeline(
      [
        reviewComment(1, 0),
        reviewComment(2, 10, { inReplyToId: 1 }),
        comment(3, { createdAt: at(5) }),
      ],
      []
    );

    expect(githubEntries(entries).map((entry) => entry.item.id)).toEqual([
      1, 3,
    ]);
  });

  it('resolves reply-to-reply chains to the same root', () => {
    const entries = buildTimeline(
      [
        reviewComment(1, 0),
        reviewComment(2, 1, { inReplyToId: 1 }),
        reviewComment(3, 2, { inReplyToId: 2 }),
      ],
      []
    );

    expect(entries).toHaveLength(1);
    const [thread] = githubEntries(entries);
    expect(thread?.item.id).toBe(1);
    expect(thread?.replies.map((reply) => reply.id)).toEqual([2, 3]);
  });

  it('treats a reply whose parent is missing as its own root', () => {
    const entries = buildTimeline(
      [reviewComment(2, 1, { inReplyToId: 999 })],
      []
    );

    expect(entries).toHaveLength(1);
    const [entry] = githubEntries(entries);
    expect(entry?.item.id).toBe(2);
    expect(entry?.replies).toEqual([]);
  });

  it('promotes the earliest reply when the root body cleans to empty', () => {
    const entries = buildTimeline(
      [
        reviewComment(1, 0, { body: '<!-- marker only -->' }),
        reviewComment(2, 1, { inReplyToId: 1 }),
        reviewComment(3, 2, { inReplyToId: 1 }),
      ],
      []
    );

    expect(entries).toHaveLength(1);
    const [thread] = githubEntries(entries);
    expect(thread?.item.id).toBe(2);
    expect(thread?.replies.map((reply) => reply.id)).toEqual([3]);
  });

  it('drops comments whose body cleans to empty', () => {
    const entries = buildTimeline(
      [comment(1, { body: '<!-- marker only -->' })],
      []
    );

    expect(entries).toEqual([]);
  });

  it('normalizes GitHub markdown in replies as well as roots', () => {
    const entries = buildTimeline(
      [
        reviewComment(1, 0),
        reviewComment(2, 1, {
          inReplyToId: 1,
          body: '<!-- marker --><details><summary>Say more</summary>hidden</details>',
        }),
      ],
      []
    );

    const [thread] = githubEntries(entries);
    expect(thread?.replies[0]?.body).toBe(
      '<details>\n<summary>Say more</summary>\n\nhidden\n\n</details>'
    );
  });

  it('merges macro threads by their first comment timestamp', () => {
    const entries = buildTimeline(
      [comment(1, { createdAt: at(0) }), comment(2, { createdAt: at(4) })],
      [macroThread('t1', at(2))]
    );

    expect(entries.map((entry) => entry.kind)).toEqual([
      'github-comment',
      'macro-thread',
      'github-comment',
    ]);
  });

  describe('hideBots', () => {
    const bot = { authorLogin: 'coderabbitai[bot]' };

    it('drops standalone bot comments and all-bot threads', () => {
      const entries = buildTimeline(
        [
          comment(1, bot),
          reviewComment(2, 1, bot),
          reviewComment(3, 2, { inReplyToId: 2, ...bot }),
          comment(4, { createdAt: at(3) }),
        ],
        [],
        { hideBots: true }
      );

      expect(githubEntries(entries).map((entry) => entry.item.id)).toEqual([4]);
    });

    it('keeps a bot-rooted thread intact when a human replied', () => {
      const entries = buildTimeline(
        [
          reviewComment(1, 0, bot),
          reviewComment(2, 1, { inReplyToId: 1 }),
          comment(3, { ...bot, createdAt: at(2) }),
        ],
        [],
        { hideBots: true }
      );

      expect(entries).toHaveLength(1);
      const [thread] = githubEntries(entries);
      expect(thread?.item.id).toBe(1);
      expect(thread?.item.authorLogin).toBe('coderabbitai[bot]');
      expect(thread?.replies.map((reply) => reply.id)).toEqual([2]);
    });

    it('keeps everything when disabled', () => {
      const entries = buildTimeline(
        [comment(1, bot), comment(2, { createdAt: at(1) })],
        [],
        { hideBots: false }
      );

      expect(githubEntries(entries)).toHaveLength(2);
    });
  });

  describe('review adjacency', () => {
    it('anchors review-comment threads directly after their review summary', () => {
      const entries = buildTimeline(
        [
          comment(3, { createdAt: at(4) }),
          reviewComment(1, 4, { pullRequestReviewId: 100 }),
          comment(100, {
            source: 'review',
            createdAt: at(5),
            body: 'LGTM with nits',
          }),
        ],
        []
      );

      expect(githubEntries(entries).map((entry) => entry.item.id)).toEqual([
        3, 100, 1,
      ]);
    });

    it('keeps threads in place when their review has no summary entry', () => {
      const entries = buildTimeline(
        [
          reviewComment(1, 0, { pullRequestReviewId: 999 }),
          comment(2, { createdAt: at(1) }),
        ],
        []
      );

      expect(githubEntries(entries).map((entry) => entry.item.id)).toEqual([
        1, 2,
      ]);
    });

    it('orders sibling threads of one review by creation time', () => {
      const entries = buildTimeline(
        [
          reviewComment(11, 3, { pullRequestReviewId: 100 }),
          reviewComment(10, 2, { pullRequestReviewId: 100 }),
          comment(100, {
            source: 'review',
            createdAt: at(5),
            body: 'Summary',
          }),
        ],
        []
      );

      expect(githubEntries(entries).map((entry) => entry.item.id)).toEqual([
        100, 10, 11,
      ]);
    });
  });

  it('retains every submitted decision from one reviewer, including bodyless decisions', () => {
    const entries = githubEntries(
      buildTimeline(
        [
          comment(100, {
            source: 'review',
            authorId: 42,
            body: '',
            reviewState: 'approved',
            createdAt: at(1),
          }),
          comment(101, {
            source: 'review',
            authorId: 42,
            body: '',
            reviewState: 'changes_requested',
            createdAt: at(2),
          }),
          comment(102, {
            source: 'review',
            authorId: 42,
            body: '',
            reviewState: 'dismissed',
            createdAt: at(3),
          }),
          comment(103, {
            source: 'review',
            authorId: 42,
            body: 'Explanation',
            reviewState: 'approved',
            createdAt: at(4),
          }),
        ],
        []
      )
    );
    expect(
      entries.map(({ item }) => [item.id, item.reviewState, item.authorId])
    ).toEqual([
      [100, 'approved', 42],
      [101, 'changes_requested', 42],
      [102, 'dismissed', 42],
      [103, 'approved', 42],
    ]);
    expect(entries[3]?.item.body).toBe('Explanation');
  });

  it('drops empty commented reviews while retaining the threads and their submission order', () => {
    const review = comment(100, {
      source: 'review',
      body: '',
      reviewState: 'commented',
      createdAt: at(5),
    });
    expect(buildTimeline([review], [])).toEqual([]);
    const entries = githubEntries(
      buildTimeline(
        [
          reviewComment(1, 0, { pullRequestReviewId: 100 }),
          comment(2, { createdAt: at(3) }),
          review,
        ],
        []
      )
    );
    expect(entries.map(({ item }) => item.id)).toEqual([2, 1]);
    expect(entries[1]?.ts).toBeGreaterThan(Date.parse(at(5)));
  });

  it('hides bot decisions and drops commented anchors whose only threads are hidden bots', () => {
    const entries = buildTimeline(
      [
        comment(100, {
          source: 'review',
          authorLogin: 'automation[bot]',
          body: '',
          reviewState: 'approved',
        }),
        comment(101, { source: 'review', body: '', reviewState: 'commented' }),
        reviewComment(1, 0, {
          authorLogin: 'automation[bot]',
          pullRequestReviewId: 101,
        }),
        comment(102, { source: 'review', body: '', reviewState: 'approved' }),
      ],
      [],
      { hideBots: true }
    );
    expect(githubEntries(entries).map(({ item }) => item.id)).toEqual([102]);
  });
  it('keeps colliding ids from GitHub source namespaces separate', () => {
    const entries = githubEntries(
      buildTimeline(
        [
          comment(1, {
            source: 'review',
            body: '',
            reviewState: 'approved',
            createdAt: at(5),
          }),
          comment(1, {
            source: 'issue_comment',
            body: 'Conversation',
            createdAt: at(1),
          }),
          reviewComment(1, 0, { body: 'Thread', pullRequestReviewId: 1 }),
          reviewComment(2, 2, {
            body: 'Reply',
            inReplyToId: 1,
            pullRequestReviewId: 1,
          }),
        ],
        []
      )
    );
    expect(entries.map(({ item }) => item.source)).toEqual([
      'issue_comment',
      'review',
      'review_comment',
    ]);
    expect(entries[2]?.replies.map(({ id }) => id)).toEqual([2]);
  });
});

describe('PR page timeline', () => {
  it('keeps a bodyless review before its previously drafted file thread', () => {
    const entries = githubEntries(
      prPageTimeline([
        {
          id: 7,
          source: 'review',
          body: '',
          reviewState: 'approved',
          authorLogin: 'example-user',
          createdAt: at(3),
        },
        {
          id: 8,
          source: 'review_comment',
          body: 'File note',
          path: 'src/example.ts',
          pullRequestReviewId: 7,
          createdAt: at(1),
        },
        {
          id: 9,
          source: 'issue_comment',
          body: 'Later note',
          createdAt: at(4),
        },
      ])
    );
    expect(entries.map((entry) => entry.item.id)).toEqual([7, 8, 9]);
    expect(entries[0].item).toMatchObject({
      reviewState: 'approved',
      body: '',
    });
    expect(entries[1].ts).toBeGreaterThan(entries[0].ts);
  });

  it('separates GitHub id namespaces and interleaves pushes by timestamp', () => {
    const feed = prPageTimelineFeed(
      [
        {
          id: 1,
          source: 'issue_comment',
          body: 'Discussion note',
          createdAt: at(0),
        },
        {
          id: 1,
          source: 'review',
          body: 'Review summary',
          reviewState: 'commented',
          createdAt: at(2),
        },
      ],
      [{ id: 'example-push', label: 'Updated branch', createdAt: at(1) }]
    );
    expect(feed.map((entry) => entry.kind)).toEqual([
      'comment',
      'push',
      'review',
    ]);
    expect(new Set(feed.map((entry) => entry.key)).size).toBe(3);
  });

  it('removes a bot root without losing its human reply', () => {
    const entries = githubEntries(
      prPageTimeline(
        [
          {
            id: 1,
            source: 'review_comment',
            authorLogin: 'example[bot]',
            body: 'Generated note',
            createdAt: at(0),
          },
          {
            id: 2,
            source: 'review_comment',
            authorLogin: 'octocat',
            body: 'Human reply',
            inReplyToId: 1,
            createdAt: at(1),
          },
        ],
        true
      )
    );
    expect(entries).toHaveLength(1);
    expect(entries[0].item.id).toBe(2);
  });

  it('does not invent an event for an empty unsubmitted or unthreaded comment review', () => {
    expect(prPageTimeline([{ id: 1, source: 'review', body: '' }])).toEqual([]);
    expect(
      prPageTimeline([
        { id: 2, source: 'review', body: '', reviewState: 'commented' },
      ])
    ).toEqual([]);
  });

  it('nests review threads under bodyless decisions without merging reply chains or colliding ids', () => {
    const feed = prPageTimelineFeed(
      [
        comment(7, { source: 'issue_comment', createdAt: at(0) }),
        comment(7, {
          source: 'review',
          body: '',
          reviewState: 'approved',
          createdAt: at(5),
        }),
        reviewComment(7, 2, { pullRequestReviewId: 7 }),
        reviewComment(8, 3, { pullRequestReviewId: 7, inReplyToId: 7 }),
        reviewComment(9, 1, { pullRequestReviewId: 7 }),
        comment(10, {
          source: 'review',
          body: 'Summary',
          reviewState: 'changes_requested',
          createdAt: at(6),
        }),
        reviewComment(11, 4, { pullRequestReviewId: 10 }),
      ],
      []
    );
    expect(feed.map((entry) => entry.kind)).toEqual([
      'comment',
      'review',
      'review',
    ]);
    const reviews = feed.filter((entry) => entry.kind === 'review');
    expect(reviews.map((entry) => entry.review.id)).toEqual([7, 10]);
    expect(reviews[0].threads.map((entry) => entry.comment.id)).toEqual([9, 7]);
    expect(reviews[0].threads[1].replies.map((reply) => reply.id)).toEqual([8]);
    expect(reviews[1].threads.map((entry) => entry.comment.id)).toEqual([11]);
  });

  it('keeps inline threads standalone when their empty commented review disappears', () => {
    const feed = prPageTimelineFeed(
      [
        comment(7, {
          source: 'review',
          body: '<!-- marker -->',
          reviewState: 'commented',
          createdAt: at(5),
        }),
        reviewComment(8, 1, { pullRequestReviewId: 7 }),
        reviewComment(9, 2, { pullRequestReviewId: 7, inReplyToId: 8 }),
      ],
      []
    );
    expect(feed).toHaveLength(1);
    expect(feed[0]).toMatchObject({
      kind: 'comment',
      comment: { id: 8 },
      replies: [{ id: 9 }],
    });
  });

  it('promotes human threads when their review is hidden by the bot filter', () => {
    const feed = prPageTimelineFeed(
      [
        comment(7, {
          source: 'review',
          body: '',
          reviewState: 'approved',
          authorLogin: 'example[bot]',
          createdAt: at(5),
        }),
        reviewComment(8, 1, { pullRequestReviewId: 7 }),
      ],
      [],
      true
    );
    expect(feed).toHaveLength(1);
    expect(feed[0]).toMatchObject({ kind: 'comment', comment: { id: 8 } });
  });
});

describe('page-session review-thread disclosure', () => {
  it('starts outdated threads closed without mistaking missing anchors or current lines for outdatedness', () => {
    createRoot((dispose) => {
      const threads = createPrThreadDisclosure(() => 'page-1');
      expect(threads.isOpen(reviewComment(1, 0, { originalLine: 12 }))).toBe(
        false
      );
      expect(
        threads.isOpen(reviewComment(2, 0, { line: null, originalLine: 12 }))
      ).toBe(false);
      expect(
        threads.isOpen(reviewComment(3, 0, { line: 15, originalLine: 12 }))
      ).toBe(true);
      expect(threads.isOpen(reviewComment(4, 0))).toBe(true);
      dispose();
    });
  });

  it('retains independent choices across filtering, reparenting and refreshed comment objects', () => {
    createRoot((dispose) => {
      const threads = createPrThreadDisclosure(() => 'page-1');
      const outdated = reviewComment(1, 0, { originalLine: 12 });
      const other = reviewComment(2, 0, { originalLine: 18 });
      threads.setOpen(outdated, true);
      threads.setOpen(other, false);
      const filtered = prPageTimelineFeed([other], [], true);
      expect(
        filtered[0].kind === 'comment' && threads.isOpen(filtered[0].comment)
      ).toBe(false);
      const refreshed = prPageTimelineFeed(
        [
          { ...outdated, pullRequestReviewId: 7 },
          { ...other, pullRequestReviewId: 7 },
          comment(7, { source: 'review', reviewState: 'approved', body: '' }),
        ],
        []
      );
      const review = refreshed.find((entry) => entry.kind === 'review');
      if (!review || review.kind !== 'review')
        throw new Error('Expected review');
      expect(
        review.threads.map((thread) => threads.isOpen(thread.comment))
      ).toEqual([true, false]);
      threads.setOpen(other, true);
      expect(threads.isOpen({ ...other, body: 'Updated text' })).toBe(true);
      dispose();
    });
  });

  it('isolates choices by page and account without persisting beyond the owner', () => {
    createRoot((dispose) => {
      const [scope, setScope] = createSignal('account-1:page-1');
      const threads = createPrThreadDisclosure(scope);
      const outdated = reviewComment(1, 0, { originalLine: 15 });
      threads.setOpen(outdated, true);
      expect(threads.isOpen(comment(1))).toBe(true);
      setScope('account-1:page-2');
      expect(threads.isOpen(outdated)).toBe(false);
      threads.setOpen(outdated, true);
      setScope('account-2:page-1');
      expect(threads.isOpen(outdated)).toBe(false);
      setScope('account-1:page-1');
      expect(threads.isOpen(outdated)).toBe(true);
      const nextSession = createPrThreadDisclosure(scope);
      expect(nextSession.isOpen(outdated)).toBe(false);
      dispose();
    });
  });

  it('notifies mounted consumers when their thread or page scope changes, not for sibling choices', () => {
    createRoot((dispose) => {
      const [scope, setScope] = createSignal('page-1');
      const threads = createPrThreadDisclosure(scope);
      const outdated = reviewComment(1, 0, { originalLine: 15 });
      const observed: boolean[] = [];
      createComputed(() => observed.push(threads.isOpen(outdated)));
      threads.setOpen(outdated, true);
      threads.setOpen(reviewComment(2, 0, { originalLine: 17 }), true);
      setScope('page-2');
      setScope('page-1');
      threads.setOpen(outdated, false);
      expect(observed).toEqual([false, true, false, true, false]);
      dispose();
    });
  });

  it('keeps current threads expanded and ignores stale collapse requests without losing the outdated choice', () => {
    createRoot((dispose) => {
      const threads = createPrThreadDisclosure(() => 'page-1');
      const outdated = reviewComment(1, 0, { originalLine: 12 });
      const current = { ...outdated, line: 12 };
      threads.setOpen(outdated, true);
      threads.setOpen(current, false);
      expect(threads.isOpen(current)).toBe(true);
      expect(threads.isOpen(outdated)).toBe(true);
      expect(threads.isCollapsible(current)).toBe(false);
      dispose();
    });
  });
});

it('keeps root bot context for each human reply while hiding every bot entry', () => {
  const comments = [
    reviewComment(1, 0, { authorLogin: 'example[bot]', body: 'Bot root' }),
    reviewComment(2, 1, {
      authorLogin: 'example-user',
      inReplyToId: 1,
      body: 'Human reply',
    }),
    reviewComment(3, 2, {
      authorLogin: 'example[bot]',
      inReplyToId: 1,
      body: 'Bot reply',
    }),
    reviewComment(4, 3, {
      authorLogin: 'another-user',
      inReplyToId: 1,
      body: 'Second human reply',
    }),
  ];
  const hidden = prPageTimelineFeed(comments, [], true);
  expect(hidden).toHaveLength(2);
  expect(
    hidden.map((entry) => entry.kind === 'comment' && entry.comment.id)
  ).toEqual([2, 4]);
  for (const entry of hidden) {
    if (entry.kind !== 'comment') throw new Error('Expected comment');
    expect(entry.replyTo?.id).toBe(1);
    expect(entry.replyTo?.body).toBe('Bot root');
    expect(entry.replies).toEqual([]);
  }
  const shown = prPageTimelineFeed(comments, [], false);
  expect(shown).toHaveLength(1);
  expect(shown[0].kind === 'comment' && shown[0].replies).toHaveLength(3);
});

it('orders visible human replies by their own time instead of their hidden bot root', () => {
  const feed = prPageTimelineFeed(
    [
      reviewComment(1, 0, { authorLogin: 'example[bot]' }),
      comment(2, {
        source: 'issue_comment',
        createdAt: at(1),
        authorLogin: 'example-user',
      }),
      reviewComment(3, 2, { authorLogin: 'example-user', inReplyToId: 1 }),
    ],
    [],
    true
  );
  expect(
    feed.map((entry) => entry.kind === 'comment' && entry.comment.id)
  ).toEqual([2, 3]);
  expect(feed.map((entry) => entry.ts)).toEqual([
    Date.parse(at(1)),
    Date.parse(at(2)),
  ]);
});

const CAPTURED_PATCH = `diff --git a/src/example.ts b/src/example.ts
--- a/src/example.ts
+++ b/src/example.ts
@@ -1,3 +1,4 @@
 old
-removed
+inserted
+extra
 unchanged
@@ -30,2 +31,2 @@
-before
+after
 rest
`;

describe('rendered diff thread anchors', () => {
  const diff = parsePatch(CAPTURED_PATCH).get('src/example.ts');

  it('keeps endpoint rows inline on the captured side only', () => {
    expect(
      prPageThreadHasRenderedRow(
        reviewComment(1, 1, {
          path: 'src/example.ts',
          line: 4,
          diffSide: 'additions',
        }),
        diff
      )
    ).toBe(true);
    expect(
      prPageThreadHasRenderedRow(
        reviewComment(2, 1, {
          path: 'src/example.ts',
          line: 4,
          diffSide: 'deletions',
        }),
        diff
      )
    ).toBe(false);
  });

  it('leaves missing rows and absent hunks out of inline annotations', () => {
    const missing = reviewComment(3, 1, {
      path: 'src/example.ts',
      line: 16,
      diffSide: 'additions',
    });
    expect(prPageThreadHasRenderedRow(missing, diff)).toBe(false);
    expect(prPageThreadHasRenderedRow(missing)).toBe(false);
  });
});
describe('captured review comment context', () => {
  const diffs = parsePatch(CAPTURED_PATCH);

  it('selects the captured hunk and keeps current and original anchors separate', () => {
    const current = prCommentDiffContext(
      reviewComment(10, 1, {
        path: 'src/example.ts',
        line: 3,
        originalLine: 2,
        diffSide: 'additions',
      }),
      diffs
    );
    expect(current).toMatchObject({
      path: 'src/example.ts',
      line: 3,
      side: 'additions',
      long: false,
    });
    expect(current?.diff.hunks).toHaveLength(1);
    expect(current?.diff.additionLines).toContain('inserted\n');
    expect(current?.diff.additionLines).not.toContain('after\n');

    const original = prCommentDiffContext(
      reviewComment(11, 1, {
        path: 'src/example.ts',
        originalLine: 30,
      }),
      diffs
    );
    expect(original).toMatchObject({ line: 30, side: 'deletions' });
    expect(original?.diff.hunks[0]?.hunkContent[0]?.deletionLineIndex).toBe(0);
    expect(original?.diff.hunks[0]?.hunkContent[0]?.additionLineIndex).toBe(0);
    expect(original?.diff.deletionLines).toContain('before\n');
    expect(original?.diff.deletionLines).not.toContain('removed\n');
  });

  it('uses the captured original line with an explicit additions side', () => {
    const context = prCommentDiffContext(
      reviewComment(17, 1, {
        path: 'src/example.ts',
        line: 99,
        originalLine: 31,
        diffSide: 'additions',
      }),
      diffs
    );
    expect(context).toMatchObject({ line: 31, side: 'additions' });
    expect(context?.diff.additionLines).toContain('after\n');
    expect(context?.diff.additionLines).not.toContain('inserted\n');
  });

  it('matches an original line on additions when no side was captured', () => {
    const context = prCommentDiffContext(
      reviewComment(21, 1, { path: 'src/example.ts', originalLine: 32 }),
      diffs
    );
    expect(context).toMatchObject({ line: 32, side: 'additions' });
    expect(context?.diff.additionLines).toContain('after\n');
  });

  it('prefers a captured current line over an original line in another hunk', () => {
    const context = prCommentDiffContext(
      reviewComment(18, 1, {
        path: 'src/example.ts',
        line: 3,
        originalLine: 30,
      }),
      diffs
    );
    expect(context).toMatchObject({ line: 3 });
    expect(context?.side).toBeUndefined();
    expect(context?.diff.additionLines).toContain('inserted\n');
    expect(context?.diff.additionLines).not.toContain('after\n');
  });

  it('previews one replacement hunk without guessing the missing side', () => {
    const context = prCommentDiffContext(
      reviewComment(19, 1, { path: 'src/example.ts', originalLine: 1 }),
      diffs
    );
    expect(context).toMatchObject({ line: 1, path: 'src/example.ts' });
    expect(context?.side).toBeUndefined();
    expect(context?.diff.hunks).toHaveLength(1);
    expect(context?.diff.deletionLines).toContain('removed\n');
    expect(context?.diff.additionLines).toContain('inserted\n');
    expect(context?.diff.additionLines).not.toContain('after\n');
  });

  it('leaves a plain pill when an unknown-side line spans different hunks', () => {
    const patch = parsePatch(`diff --git a/src/overlap.ts b/src/overlap.ts
--- a/src/overlap.ts
+++ b/src/overlap.ts
@@ -1 +10 @@
-old
+new
@@ -10 +20 @@
-before
+after
`);
    expect(
      prCommentDiffContext(
        reviewComment(20, 1, { path: 'src/overlap.ts', originalLine: 10 }),
        patch
      )
    ).toBeUndefined();
  });

  it('leaves a plain pill without a matching file or captured line', () => {
    expect(
      prCommentDiffContext(
        reviewComment(12, 1, { path: 'src/other.ts', line: 3 }),
        diffs
      )
    ).toBeUndefined();
    expect(
      prCommentDiffContext(
        reviewComment(13, 1, { path: 'src/example.ts', line: 16 }),
        diffs
      )
    ).toBeUndefined();
    expect(
      prCommentDiffContext(
        reviewComment(14, 1, { path: 'src/example.ts', line: 3 }),
        new Map()
      )
    ).toBeUndefined();
  });

  it('opens a renamed captured file by its current identity', () => {
    const renamed = parsePatch(`diff --git a/src/old.ts b/src/new.ts
similarity index 80%
rename from src/old.ts
rename to src/new.ts
--- a/src/old.ts
+++ b/src/new.ts
@@ -1 +1 @@
-old
+new
`);
    const context = prCommentDiffContext(
      reviewComment(16, 1, { path: 'src/old.ts', originalLine: 1 }),
      renamed
    );
    expect(context?.path).toBe('src/new.ts');
    expect(context?.diff.prevName).toBe('src/old.ts');
  });

  it('marks long captured hunks for expansion without dropping their lines', () => {
    const patch = `diff --git a/src/long.ts b/src/long.ts
--- a/src/long.ts
+++ b/src/long.ts
@@ -1,14 +1,14 @@
${Array.from({ length: 14 }, (_, index) => ` line ${index + 1}`).join('\n')}
`;
    const context = prCommentDiffContext(
      reviewComment(15, 1, { path: 'src/long.ts', line: 13 }),
      parsePatch(patch)
    );
    expect(context?.long).toBe(true);
    expect(context?.diff.unifiedLineCount).toBeGreaterThan(12);
    expect(context?.diff.additionLines).toHaveLength(14);
  });
});

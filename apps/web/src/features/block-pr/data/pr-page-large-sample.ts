import { generatedChanges } from '@app/components/diff-view/debug/fixtures';
import type { PrPageComment } from '../context/pr-page-read-model';

/** The added file in the large sample, long enough to need line windowing. */
export const LARGE_SAMPLE_HUGE_PATH = 'src/generated/huge_table.ts';
const HUGE_LINE_COUNT = 5_000;
const GENERATED_FILE_COUNT = 499;

const LONG_BODY = [
  'This needs a closer look before it merges.',
  '',
  ...Array.from(
    { length: 12 },
    (_, index) =>
      `- Point ${index + 1}: the generated values should stay stable across runs, and the review should confirm each one.`
  ),
  '',
  '```ts',
  'export function example(value: number) {',
  '  return value * 2;',
  '}',
  '```',
].join('\n');

function timestamp(minutes: number) {
  return new Date(Date.UTC(2026, 0, 2) + minutes * 60_000).toISOString();
}

/**
 * Gallery/test fixture only: a pull request with 500 files, one 5,000-line
 * file, and a discussion of about 300 entries with reviews, threads and pushes.
 */
export function largeSampleChanges() {
  const generated = generatedChanges(GENERATED_FILE_COUNT);
  const hugePatch = [
    `diff --git a/${LARGE_SAMPLE_HUGE_PATH} b/${LARGE_SAMPLE_HUGE_PATH}`,
    'new file mode 100644',
    '--- /dev/null',
    `+++ b/${LARGE_SAMPLE_HUGE_PATH}`,
    `@@ -0,0 +1,${HUGE_LINE_COUNT} @@`,
    ...Array.from(
      { length: HUGE_LINE_COUNT },
      (_, index) =>
        `+export const row${index + 1} = { id: ${index + 1}, label: 'Row ${index + 1}', enabled: ${index % 3 === 0} };`
    ),
  ].join('\n');
  const middle = Math.floor(GENERATED_FILE_COUNT / 2);
  const files = [
    ...generated.files.slice(0, middle),
    {
      path: LARGE_SAMPLE_HUGE_PATH,
      kind: 'added' as const,
      additions: HUGE_LINE_COUNT,
      deletions: 0,
      binary: false,
      patchOmitted: false,
    },
    ...generated.files.slice(middle),
  ];
  const patch = `${generated.patch}${hugePatch}\n`;

  const comments: PrPageComment[] = [];
  let id = 1_000;
  let minute = 0;
  const reviewer = (index: number) => `reviewer-${index % 7}`;
  const reviewStates = [
    'approved',
    'changes_requested',
    'commented',
    'dismissed',
  ] as const;
  // Each review owns two inline threads with replies; the next 30 threads
  // stand alone at timeline level. Generated files change line 4 first.
  const thread = (
    path: string,
    line: number,
    reviewId: number | undefined,
    index: number
  ) => {
    const root = ++id;
    comments.push({
      id: root,
      source: 'review_comment',
      pullRequestReviewId: reviewId,
      path,
      line,
      diffSide: 'additions',
      body: index % 5 === 0 ? LONG_BODY : `Inline note ${index} on ${path}.`,
      authorLogin: reviewer(index),
      authorId: 200 + (index % 7),
      createdAt: timestamp(++minute),
    });
    for (let reply = 0; reply < index % 3; reply += 1) {
      comments.push({
        id: ++id,
        source: 'review_comment',
        pullRequestReviewId: reviewId,
        inReplyToId: root,
        path,
        line,
        diffSide: 'additions',
        body: `Reply ${reply + 1} to note ${index}.`,
        authorLogin: reviewer(index + reply + 1),
        authorId: 200 + ((index + reply + 1) % 7),
        createdAt: timestamp(++minute),
      });
    }
  };
  for (let review = 0; review < 40; review += 1) {
    const reviewId = ++id;
    comments.push({
      id: reviewId,
      source: 'review',
      reviewState: reviewStates[review % reviewStates.length],
      body: review % 2 === 0 ? `Review summary ${review + 1}.` : '',
      authorLogin: reviewer(review),
      authorId: 200 + (review % 7),
      createdAt: timestamp(++minute),
    });
    for (let index = 0; index < 2; index += 1) {
      const file = generated.files[(review * 12 + index * 5) % middle];
      if (file) thread(file.path, 4, reviewId, review * 2 + index);
    }
  }
  for (let index = 0; index < 30; index += 1) {
    const file = generated.files[middle + ((index * 7) % middle)];
    if (file) thread(file.path, 4, undefined, 80 + index);
  }
  for (const line of [1_200, 3_000, 4_800])
    thread(LARGE_SAMPLE_HUGE_PATH, line, undefined, line);
  for (let index = 0; index < 200; index += 1) {
    comments.push({
      id: ++id,
      source: 'issue_comment',
      body:
        index % 4 === 0
          ? LONG_BODY
          : `Discussion comment ${index + 1} about the generated files.`,
      authorLogin: index % 9 === 0 ? 'build-bot[bot]' : reviewer(index),
      authorId: 300 + (index % 9),
      createdAt: timestamp(++minute),
    });
  }
  const pushes = Array.from({ length: 50 }, (_, index) => ({
    id: `large-push-${index}`,
    createdAt: timestamp(index * 7 + 3),
    label: `Pushed ${index + 1} commits`,
  }));
  return { files, patch, comments, pushes };
}

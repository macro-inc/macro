import { parsePatch } from '@app/components/diff-view/model/patch';
import { For } from 'solid-js';
import type { PrPageComment } from '../../context/pr-page-read-model';
import { SamplePreview } from './pr-page-preview';
import { PrTimelineComment } from './pr-timeline';

const path = 'src/example.ts';
const short = parsePatch(`diff --git a/${path} b/${path}
--- a/${path}
+++ b/${path}
@@ -1,3 +1,3 @@
 const title = 'Example';
-return 'old';
+return 'new';
 const done = true;`);
const long = parsePatch(`diff --git a/${path} b/${path}
--- a/${path}
+++ b/${path}
@@ -1,18 +1,18 @@
${Array.from({ length: 18 }, (_, index) => (index === 8 ? '-line 9\n+updated line 9' : ` line ${index + 1}`)).join('\n')}`);

const cases = [
  { title: 'Short captured context', diffs: short, line: 2 },
  { title: 'Absent captured context', diffs: new Map(), line: 2 },
  { title: 'Long captured context', diffs: long, line: 9 },
  {
    title: 'Outdated review thread',
    diffs: new Map(),
    line: null,
    originalLine: 2,
    body: 'Please **keep this example** consistent with the [shared component](https://example.com).\nThe existing implementation handles the empty state and keyboard navigation, so reuse it instead of introducing a second path.',
  },
  {
    title: 'Outdated without replies',
    diffs: new Map(),
    line: null,
    originalLine: 2,
    replyCount: 0,
  },
  {
    title: 'Outdated with multiple replies',
    diffs: new Map(),
    line: null,
    originalLine: 2,
    replyCount: 2,
  },
];

/** Shared timeline rows own the reference between the author and body. */
export function PrCommentContextPreview() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <For each={cases}>
        {(item, index) => {
          const comment: PrPageComment = {
            id: 100 + index(),
            source: 'review_comment',
            path,
            line: item.line,
            originalLine: item.originalLine,
            diffSide: 'additions',
            authorLogin: 'example-reviewer',
            authorId: 101,
            body: item.body ?? 'Please keep this example consistent.',
            createdAt: '2026-01-03T00:00:00Z',
          };
          return (
            <SamplePreview reviewWrites={false}>
              {() => (
                <div class="min-w-0 rounded-lg bg-panel p-4">
                  <h3 class="text-sm font-medium">{item.title}</h3>
                  <PrTimelineComment
                    threadRoot={comment}
                    comment={comment}
                    replies={Array.from(
                      { length: item.replyCount ?? 1 },
                      (_, replyIndex) => ({
                        ...comment,
                        id: comment.id + 100 + replyIndex,
                        inReplyToId: comment.id,
                        authorLogin: 'example-user',
                        body: 'Follow-up on this review thread.',
                      })
                    )}
                    diffs={item.diffs}
                    onFile={() => undefined}
                  />
                </div>
              )}
            </SamplePreview>
          );
        }}
      </For>
    </div>
  );
}

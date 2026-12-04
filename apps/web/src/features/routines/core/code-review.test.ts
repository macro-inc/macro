import type { RoutineTask } from '@service-scheduled-action/generated/schemas';
import { describe, expect, it } from 'vitest';
import {
  type CodeUpgradeRecord,
  pendingCodeReview,
  taskSdk,
} from './code-review';
import { diffLines, diffWords } from './text-diff';

const task = (source: string, sdk?: string): RoutineTask => ({
  steps: [
    { type: 'code', title: 'File invoices', source },
    { type: 'agent', model: 'm', instructions: 'Summarize' },
  ],
  ...(sdk ? { sdk } : {}),
});

const needsUpdate = (proposal?: RoutineTask): CodeUpgradeRecord => ({
  toSdk: '0.3.0+new',
  outcome: 'needs_update',
  reason: '“File invoices” failed a dry run.',
  previousTask: task('macro.tasks.create(x)', '0.2.0+old'),
  task: proposal,
});

describe('code review', () => {
  it('shows the newest upgrade that paused the routine, with what changed', () => {
    const review = pendingCodeReview(
      [needsUpdate(task('macro.tasks.add(x)', '0.3.0+new'))],
      '0.2.0+old'
    );
    expect(review).toEqual({
      reason: '“File invoices” failed a dry run.',
      sdk: '0.3.0+new',
      proposal: {
        task: task('macro.tasks.add(x)', '0.3.0+new'),
        changes: [
          {
            title: 'File invoices',
            before: 'macro.tasks.create(x)',
            after: 'macro.tasks.add(x)',
          },
        ],
      },
    });
  });

  it('lists a sub-routine’s rewritten code under its name', () => {
    const withDefinition = (source: string): RoutineTask => ({
      ...task('macro.tasks.create(x)'),
      sub_routines: [
        {
          id: 'follow_up',
          name: 'Follow up',
          trigger: { type: 'once' },
          steps: [{ type: 'code', title: 'Nudge', source }],
        },
      ],
    });
    const review = pendingCodeReview(
      [
        {
          ...needsUpdate(withDefinition('macro.email.send(y)')),
          previousTask: withDefinition('macro.email.post(y)'),
        },
      ],
      '0.2.0+old'
    );
    expect(review?.proposal?.changes).toEqual([
      {
        title: 'Follow up · Nudge',
        before: 'macro.email.post(y)',
        after: 'macro.email.send(y)',
      },
    ]);
  });

  it('has nothing to approve when the model wrote no update', () => {
    expect(pendingCodeReview([needsUpdate()], '0.2.0+old')?.proposal).toBe(
      undefined
    );
  });

  it('is resolved once a save checks the code against that SDK, or a later upgrade went through', () => {
    expect(pendingCodeReview([needsUpdate()], '0.3.0+new')).toBeUndefined();
    expect(
      pendingCodeReview(
        [{ ...needsUpdate(), outcome: 'checked', reason: null }, needsUpdate()],
        '0.2.0+old'
      )
    ).toBeUndefined();
    expect(pendingCodeReview([], undefined)).toBeUndefined();
  });

  it('reads the SDK a stored task was checked against', () => {
    expect(taskSdk(task('x', '0.2.0+old'))).toBe('0.2.0+old');
    expect(taskSdk({ steps: [] })).toBeUndefined();
    expect(
      taskSdk({ prompt: '', user_prompt: 'Summarize', model: 'm' })
    ).toBeUndefined();
  });
});

describe('text diffs', () => {
  it('marks the words a rewrite inserts, apart from punctuation', () => {
    expect(
      diffWords(
        'Check tasks due within 3 days.',
        'Check tasks due within 3 days and overdue tasks.'
      )
    ).toEqual([
      { text: 'Check tasks due within 3 days', change: 'same' },
      { text: ' and overdue tasks', change: 'added' },
      { text: '.', change: 'same' },
    ]);
  });

  it('marks removed and added lines of code', () => {
    expect(diffLines('a\nb\nc\n', 'a\nB\nc\nd\n')).toEqual([
      { text: 'a\n', change: 'same' },
      { text: 'b\n', change: 'removed' },
      { text: 'B\n', change: 'added' },
      { text: 'c\n', change: 'same' },
      { text: 'd\n', change: 'added' },
    ]);
  });
});

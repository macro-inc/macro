import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import { notificationMessageParts } from './notification-message';

const NOTIFICATION = [
  '<system_notification source="github" repo="github.com/macro-inc/macro" conclusion="success" checks="27" subscriptionType="github:ci:branch">',
  'All 27 CI checks completed without failures.',
  '</system_notification>',
].join('\n');

const isNotification = (message: FoldedMessage) =>
  notificationMessageParts(message) !== undefined;

const message = (
  author: 'user' | 'agent',
  parts: FoldedMessage['parts']
): FoldedMessage =>
  ({
    turn: 1,
    author:
      author === 'user' ? { kind: 'user', userId: null } : { kind: 'agent' },
    parts,
    stop: null,
  }) as unknown as FoldedMessage;

describe('notificationMessageParts', () => {
  it('recognises a prompt Cursor wrote from a subscription event', () => {
    expect(
      isNotification(
        message('user', [{ kind: 'text', text: `\n${NOTIFICATION}\n` }])
      )
    ).toBe(true);
  });

  it('recognises several notifications delivered as one prompt', () => {
    expect(
      isNotification(
        message('user', [
          { kind: 'text', text: `${NOTIFICATION}\n\n${NOTIFICATION}` },
        ])
      )
    ).toBe(true);
  });

  it('leaves a prompt a person typed around a pasted notification as theirs', () => {
    expect(
      isNotification(
        message('user', [
          { kind: 'text', text: `Look at this:\n${NOTIFICATION}` },
        ])
      )
    ).toBe(false);
    expect(
      isNotification(
        message('user', [
          { kind: 'text', text: NOTIFICATION },
          { kind: 'text', text: 'and fix it' },
        ])
      )
    ).toBe(false);
  });

  it('never reads an agent reply or an empty message as a notification', () => {
    expect(
      isNotification(message('agent', [{ kind: 'text', text: NOTIFICATION }]))
    ).toBe(false);
    expect(isNotification(message('user', []))).toBe(false);
  });

  it.each([
    `${NOTIFICATION}\nPlease fix this\n${NOTIFICATION}`,
    `<system_notification source="github">${NOTIFICATION}</system_notification>`,
    `\`\`\`xml\n${NOTIFICATION}\n\`\`\``,
  ])(
    'keeps mixed, nested, or code-fenced content in a prompt bubble',
    (text) => {
      expect(isNotification(message('user', [{ kind: 'text', text }]))).toBe(
        false
      );
    }
  );

  const task = (fields: string) =>
    [
      '<task>',
      fields,
      'detail: This is the last output of the subagent:',
      'status: unrelated words',
      '</task>',
    ].join('\n');
  const completion = (...tasks: string[]) =>
    [
      '<timestamp>Monday, Dec 7, 2026, 8:41 AM (UTC)</timestamp>',
      '<system_notification>',
      'The following task has finished. If you were already aware, ignore this notification and do not restate prior responses.',
      '',
      ...tasks,
      '</system_notification>',
      '<user_query>Perform any necessary follow-up actions in response to the subagent completion above.</user_query>',
    ].join('\n');

  it('shows a run Cursor started when a subagent finished as a task row, not a prompt', () => {
    const text = completion(
      task(
        'kind: subagent\nstatus: success\ntask_id: bc-1\ntitle: Audit the change'
      )
    );
    expect(
      notificationMessageParts(message('user', [{ kind: 'text', text }]))
    ).toEqual([
      {
        kind: 'task_notification',
        status: 'completed',
        summary: 'Subagent "Audit the change" finished',
        event: null,
      },
    ]);
  });

  it('reports each finished task, failed or stopped, and any other kind as a background task', () => {
    const text = completion(
      task('kind: subagent\nstatus: error\ntitle: Run the tests'),
      task('kind: shell\nstatus: cancelled'),
      task('kind: subagent\nstatus: something new')
    );
    expect(
      notificationMessageParts(message('user', [{ kind: 'text', text }]))
    ).toEqual([
      expect.objectContaining({
        status: 'failed',
        summary: 'Subagent "Run the tests" failed',
      }),
      expect.objectContaining({
        status: 'stopped',
        summary: 'Background task was stopped',
      }),
      expect.objectContaining({
        status: null,
        summary: 'Subagent reported back',
      }),
    ]);
  });

  it('keeps a notification with a source as text for its card inside the same envelope', () => {
    const text = `<timestamp>Monday</timestamp>\n${NOTIFICATION}\n<user_query>Look into it.</user_query>`;
    expect(
      notificationMessageParts(message('user', [{ kind: 'text', text }]))
    ).toEqual([{ kind: 'text', text: NOTIFICATION }]);
  });

  it.each([
    `Look at this:\n${completion(task('kind: subagent\nstatus: success'))}`,
    '<timestamp>Monday</timestamp>\n<system_notification>\nNothing to report.\n</system_notification>',
    '<timestamp>Monday</timestamp>\n<user_query>What changed?</user_query>',
  ])('keeps anything else Cursor-shaped in a prompt bubble', (text) => {
    expect(isNotification(message('user', [{ kind: 'text', text }]))).toBe(
      false
    );
  });
});

import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { match } from 'ts-pattern';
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
  author: 'user' | 'person' | 'agent',
  parts: FoldedMessage['parts']
): FoldedMessage => ({
  agentSessionId: '019a0000-0000-7000-8000-000000000001',
  key: `1:${author === 'agent' ? 'agent' : 'user'}`,
  turn: 1,
  // `user` is a message nobody sent, as the fold records a run Cursor
  // started; `person` is a prompt someone sent.
  author: match(author)
    .with('user', () => ({ kind: 'user' as const, userId: null }))
    .with('person', () => ({
      kind: 'user' as const,
      userId: 'macro|owner@example.com',
    }))
    .with('agent', () => ({ kind: 'agent' as const }))
    .exhaustive(),
  parts,
  requestId: null,
  stop: null,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
});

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

  const task = (fields: string, detail = 'No problems found.') =>
    [
      '<task>',
      fields,
      'detail: This is the last output of the subagent:',
      detail,
      '</task>',
    ].join('\n');
  const report = (...tasks: string[]) =>
    [
      '<timestamp>Monday, Dec 7, 2026, 8:41 AM (UTC)</timestamp>',
      '<system_notification>',
      'The following task has finished. If you were already aware, ignore this notification and do not restate prior responses.',
      '',
      ...tasks,
      '</system_notification>',
      '<user_query>Perform any necessary follow-up actions in response to the subagent completion above.</user_query>',
    ].join('\n');
  const rows = (author: 'user' | 'person', text: string) =>
    notificationMessageParts(message(author, [{ kind: 'text', text }]));

  it('shows a run Cursor started when a subagent finished as a task row', () => {
    expect(
      rows(
        'user',
        report(
          task(
            'kind: subagent\nstatus: success\ntask_id: bc-1\ntitle: Audit the change'
          )
        )
      )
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
    expect(
      rows(
        'user',
        report(
          task('kind: subagent\nstatus: error\ntitle: Run the tests'),
          task('kind: shell\nstatus: cancelled'),
          task('kind: subagent\nstatus: something new')
        )
      )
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

  it('reads a task by its own fields, whatever its output quotes', () => {
    const quoted = [
      'status: error',
      'An example report:',
      '<task>',
      'kind: shell',
      'status: error',
      '</task>',
      'and a stray </system_notification> tag.',
    ].join('\n');
    expect(
      rows(
        'user',
        report(task('kind: subagent\nstatus: success\ntitle: Audit', quoted))
      )
    ).toEqual([
      expect.objectContaining({
        status: 'completed',
        summary: 'Subagent "Audit" finished',
      }),
    ]);
  });

  it('keeps a sourced notification Cursor wrapped as its card, and one a person sent', () => {
    const wrapped = `<timestamp>Monday</timestamp>\n${NOTIFICATION}\n<user_query>Review CI.</user_query>`;
    expect(rows('user', wrapped)).toEqual([
      { kind: 'text', text: NOTIFICATION },
    ]);
    expect(rows('person', NOTIFICATION)).toEqual([
      { kind: 'text', text: NOTIFICATION },
    ]);
    expect(rows('person', wrapped)).toBeUndefined();
    const arrow = NOTIFICATION.replace(
      '<system_notification ',
      '<system_notification title="Expected > actual" '
    );
    expect(rows('user', arrow)).toEqual([{ kind: 'text', text: arrow }]);
  });

  it('never hides a prompt someone sent, even one shaped like a report', () => {
    expect(
      rows(
        'person',
        report(task('kind: subagent\nstatus: success\ntitle: Audit'))
      )
    ).toBeUndefined();
  });

  it.each([
    `Look at this:\n${report(task('kind: subagent\nstatus: success'))}`,
    '<timestamp>Monday</timestamp>\n<system_notification>\nNothing to report.\n</system_notification>',
    '<timestamp>Monday</timestamp>\n<user_query>What changed?</user_query>',
    '<system_notification data-source="internal">\nNothing to report.\n</system_notification>',
  ])('keeps anything else Cursor-shaped in a prompt bubble', (text) => {
    expect(rows('user', text)).toBeUndefined();
  });
});

import { describe, expect, it } from 'vitest';
import { parseAgentMailSnapshot } from './agent-mail';
import { emailThreadSummary } from './email-thread';
import { isEntityMessageCard, messageCardRoute } from './message-card-route';

const PR_URL = 'https://github.com/acme/widgets/pull/42';

describe('a card in a message', () => {
  it('routes each agent card kind by its block name', () => {
    expect(
      messageCardRoute({
        blockName: 'calendar',
        documentId: 'event-1',
        blockParams: { occurrenceKey: '2026-12-03' },
      })
    ).toEqual({
      kind: 'event',
      eventId: 'event-1',
      occurrenceKey: '2026-12-03',
    });
    expect(
      messageCardRoute({ blockName: 'routine', documentId: 'routine-1' })
    ).toEqual({ kind: 'routine', routineId: 'routine-1' });
    expect(
      messageCardRoute({ blockName: 'agent', documentId: 'session-1' })
    ).toEqual({ kind: 'agent-session', sessionId: 'session-1' });
    expect(
      messageCardRoute({ blockName: 'email', documentId: 'thread-1' })
    ).toEqual({ kind: 'email-thread', threadId: 'thread-1' });
    expect(
      messageCardRoute({
        blockName: 'agent-mail',
        documentId: 'snapshot-1',
        blockParams: { snapshotId: 'snapshot-1' },
      })
    ).toEqual({ kind: 'agent-mail', snapshotId: 'snapshot-1' });
  });

  it('reads a pull request from its url param or its id, and only a GitHub one', () => {
    expect(
      messageCardRoute({
        blockName: 'pr',
        documentId: 'pr-entity',
        blockParams: { url: PR_URL },
      })
    ).toEqual({ kind: 'pull-request', url: PR_URL });
    expect(messageCardRoute({ blockName: 'pr', documentId: PR_URL })).toEqual({
      kind: 'pull-request',
      url: PR_URL,
    });
    expect(
      messageCardRoute({
        blockName: 'pr',
        documentId: 'https://example.com/pull/42',
      })
    ).toEqual({ kind: 'document' });
  });

  it('keeps an agent mail card without a snapshot id, which can only say where it came from', () => {
    expect(
      messageCardRoute({
        blockName: 'agent-mail',
        documentId: 'x',
        blockParams: { snapshotId: '  ' },
      })
    ).toEqual({ kind: 'agent-mail', snapshotId: undefined });
  });

  it('draws a task as a card, and leaves every other block to the document card', () => {
    const task = messageCardRoute({ blockName: 'task', documentId: 't' });
    const doc = messageCardRoute({ blockName: 'md', documentId: 'd' });
    expect(task).toEqual({ kind: 'task', taskId: 't' });
    expect(doc).toEqual({ kind: 'document' });
    expect(isEntityMessageCard(task)).toBe(true);
    expect(isEntityMessageCard(doc)).toBe(false);
    expect(
      isEntityMessageCard(
        messageCardRoute({ blockName: 'email', documentId: 'thread-1' })
      )
    ).toBe(true);
  });
});

describe('an agent mail snapshot', () => {
  const body = {
    subject: 'Invoice 1042',
    from: 'billing@vendor.example',
    to: ['agent@team.example'],
    date: '2026-12-02T15:04:00Z',
    excerpt: 'Your invoice is attached.',
    attachmentCount: 1,
  };

  it('reads the snapshot the endpoint returns', () => {
    expect(parseAgentMailSnapshot(body)).toEqual({
      ...body,
      date: new Date('2026-12-02T15:04:00Z'),
    });
  });

  it('cuts an excerpt longer than the snapshot allows', () => {
    const snapshot = parseAgentMailSnapshot({
      ...body,
      excerpt: 'a'.repeat(400),
    });
    expect(snapshot?.excerpt).toHaveLength(280);
  });

  it('reads a malformed snapshot as nothing to show', () => {
    expect(parseAgentMailSnapshot({ ...body, to: 'agent' })).toBeUndefined();
    expect(parseAgentMailSnapshot({ ...body, date: null })?.date).toBe(
      undefined
    );
    expect(parseAgentMailSnapshot({ ...body, date: 'yesterday' })).toBe(
      undefined
    );
    expect(
      parseAgentMailSnapshot({ ...body, attachmentCount: -1 })
    ).toBeUndefined();
    expect(parseAgentMailSnapshot(null)).toBeUndefined();
  });
});

describe('an email thread summary', () => {
  it('takes the newest sent message, never a draft, and puts senders first', () => {
    const summary = emailThreadSummary([
      {
        is_draft: true,
        subject: null,
        snippet: 'my unsent reply',
        sent_at: '2026-12-03T09:00:00Z',
        from: { email: 'me@team.example' },
        to: [{ email: 'stranger@other.example' }],
      },
      {
        is_draft: false,
        subject: 'Re: Q4 plan',
        snippet: 'Sounds good, let us meet Thursday.',
        sent_at: '2026-12-02T16:30:00Z',
        from: { email: 'grace@other.example', name: 'Grace' },
        to: [{ email: 'me@team.example' }],
      },
      {
        is_draft: false,
        subject: 'Q4 plan',
        snippet: 'Here is the plan.',
        sent_at: '2026-12-01T10:00:00Z',
        from: { email: 'me@team.example', name: 'Me' },
        to: [{ email: 'grace@other.example', name: 'Grace' }],
      },
    ]);

    expect(summary).toEqual({
      subject: 'Re: Q4 plan',
      participants: ['Grace', 'Me'],
      lastMessageAt: new Date('2026-12-02T16:30:00Z'),
      excerpt: 'Sounds good, let us meet Thursday.',
    });
  });
});

import { describe, expect, it } from 'vitest';
import { message, thread } from '../tests/fixtures';
import { draftPreviewText } from './draft-preview';
import {
  selectEmlMessage,
  selectThreadMessages,
  selectThreadParticipants,
  selectThreadSender,
} from './thread-messages';

describe('thread message selection', () => {
  it.each([false, true])(
    'selects the most recently edited reply draft independently of transport order (reverse=%s)',
    (reverse) => {
      const older = message('older-draft', {
        is_draft: true,
        replying_to_id: 'parent',
        updated_at: '2026-09-01T10:00:00Z',
        internal_date_ts: '2026-09-03T10:00:00Z',
      });
      const newer = message('newer-draft', {
        is_draft: true,
        replying_to_id: 'parent',
        updated_at: '2026-09-02T10:00:00Z',
        internal_date_ts: '2026-09-01T10:00:00Z',
      });
      const drafts = reverse ? [newer, older] : [older, newer];
      expect(selectThreadMessages(thread(drafts)).draftMap.parent).toBe(newer);
      // Local replies do not have received/sent timestamps.
      older.internal_date_ts = undefined;
      newer.internal_date_ts = undefined;
      expect(selectThreadMessages(thread(drafts)).draftMap.parent).toBe(newer);
    }
  );
  it('targets the original external sender for sender actions regardless of transport order', () => {
    const original = message('original', {
      from: { email: 'originator@example.com' },
      internal_date_ts: '2026-09-01T00:00:00Z',
    });
    const later = message('later', {
      from: { email: 'newer@example.com' },
      internal_date_ts: '2026-09-06T00:00:00Z',
    });
    const viewer = message('viewer', {
      from: { email: 'VIEWER@example.com' },
      internal_date_ts: '2026-08-01T00:00:00Z',
    });
    const messages = [later, original, viewer];
    expect(selectThreadSender(thread(messages), 'viewer@example.com')).toBe(
      'originator@example.com'
    );
    expect(
      selectThreadSender(thread([...messages].reverse()), 'viewer@example.com')
    ).toBe('originator@example.com');
    expect(messages).toEqual([later, original, viewer]);
    expect(
      selectThreadSender(thread([viewer]), 'viewer@example.com')
    ).toBeUndefined();
    expect(selectThreadSender(thread([]))).toBeUndefined();
  });
  it('targets no sender while the viewer is unknown, so a sender action cannot hit the viewer', () => {
    const own = message('own', {
      from: { email: 'viewer@example.com' },
      internal_date_ts: '2026-09-01T00:00:00Z',
    });
    const reply = message('reply', {
      from: { email: 'external@example.com' },
      internal_date_ts: '2026-09-02T00:00:00Z',
    });
    expect(selectThreadSender(thread([own, reply]))).toBeUndefined();
    expect(selectThreadSender(thread([own, reply]), 'viewer@example.com')).toBe(
      'external@example.com'
    );
  });
  it('invites everyone the thread was from, to or cc, once each, without the viewer, bcc or drafts', () => {
    const later = message('later', {
      from: { email: 'Bob@example.com' },
      to: [{ email: 'VIEWER@example.com' }, { email: 'alice@example.com' }],
      cc: [{ email: 'carol@example.com' }],
      bcc: [{ email: 'hidden@example.com' }],
      internal_date_ts: '2026-09-02T00:00:00Z',
    });
    const original = message('original', {
      from: { email: 'alice@example.com' },
      to: [{ email: 'viewer@example.com' }, { email: 'bob@example.com' }],
      internal_date_ts: '2026-09-01T00:00:00Z',
    });
    const fromLogin = message('from-login', {
      from: { email: 'me@macro.example' },
      to: [{ email: 'dave@example.com' }],
      internal_date_ts: '2026-09-03T00:00:00Z',
    });
    const draft = message('draft', {
      is_draft: true,
      replying_to_id: 'later',
      to: [{ email: 'drafted@example.com' }],
      internal_date_ts: '2026-09-04T00:00:00Z',
    });
    expect(
      selectThreadParticipants(
        thread([draft, fromLogin, later, original]),
        'viewer@example.com',
        'me@macro.example'
      )
    ).toEqual([
      'alice@example.com',
      'bob@example.com',
      'carol@example.com',
      'dave@example.com',
    ]);
  });
  it('never offers a deleted draft as the reply draft or the draft to edit', () => {
    const parent = message('parent');
    const live = message('live', {
      is_draft: true,
      replying_to_id: 'parent',
      updated_at: '2026-09-02T10:00:00Z',
    });
    const deleted = message('deleted', {
      is_draft: true,
      replying_to_id: 'parent',
      updated_at: '2026-09-03T10:00:00Z',
      operation: { state: 'DELETED', revision: '3' },
    });
    expect(
      selectThreadMessages(thread([parent, live, deleted])).draftMap
    ).toEqual({ parent: live });
    const standalone = message('standalone', {
      is_draft: true,
      operation: { state: 'DELETED', revision: '1' },
    });
    expect(selectThreadMessages(thread([standalone])).messages).toEqual([]);
  });
  it('orders messages chronologically without mutating the source and separates reply drafts', () => {
    const newer = message('new', { internal_date_ts: '2026-09-02T10:00:00Z' });
    const older = message('old');
    const reply = message('reply', { is_draft: true, replying_to_id: 'old' });
    const empty = message('empty', {
      is_draft: true,
      replying_to_id: 'new',
      body_html_sanitized: '  ',
    });
    const standalone = message('standalone', { is_draft: true });
    const input = thread([newer, older, reply, empty, standalone]);
    const output = selectThreadMessages(input);
    expect(output.filtered.map((message) => message.db_id)).toEqual([
      'old',
      'new',
    ]);
    expect(output.draftMap).toEqual({ old: reply });
    expect(input.messages[0]).toBe(newer);
    expect(output.messages).toContain(standalone);
  });
  it('keeps messages from the same second in the order they were stored, whatever order they arrive in', () => {
    const second = '2026-09-02T10:00:00Z';
    const parent = message('01a23a17-0000-7000-8000-000000000001', {
      internal_date_ts: second,
    });
    const reply = message('01a23a17-0000-7000-8000-000000000002', {
      internal_date_ts: second,
    });
    const replyToReply = message('01a23a17-0000-7000-8000-000000000003', {
      internal_date_ts: second,
    });
    const expected = [parent.db_id, reply.db_id, replyToReply.db_id];
    for (const order of [
      [replyToReply, reply, parent],
      [reply, parent, replyToReply],
      [parent, replyToReply, reply],
    ]) {
      expect(
        selectThreadMessages(thread(order)).filtered.map((m) => m.db_id)
      ).toEqual(expected);
    }
  });
  it("sorts a reply in its undo window at the time it goes out, as any device reads the server's copies", () => {
    const at = (seconds: number) =>
      new Date(
        Date.parse('2026-12-01T12:00:00Z') + seconds * 1000
      ).toISOString();
    const inUndoWindow = (id: string, sentAt: number, goesOutAt: number) =>
      message(id, {
        internal_date_ts: null,
        sent_at: at(sentAt),
        scheduled_send_time: at(goesOutAt),
      });
    const delivered = (id: string, deliveredAt: number) =>
      message(id, {
        internal_date_ts: at(deliveredAt),
        sent_at: at(deliveredAt),
      });
    const incoming = message('incoming', { internal_date_ts: at(3) });
    const order = (...messages: ReturnType<typeof message>[]) =>
      selectThreadMessages(thread(messages)).filtered.map((m) => m.db_id);

    expect(order(inUndoWindow('first', 0.3, 10.3), incoming)).toEqual([
      'incoming',
      'first',
    ]);
    expect(
      order(delivered('first', 11), incoming, inUndoWindow('second', 5.3, 15.3))
    ).toEqual(['incoming', 'first', 'second']);
    expect(
      order(delivered('second', 16), incoming, delivered('first', 11))
    ).toEqual(['incoming', 'first', 'second']);
  });
  it('orders drafts without a received time among received mail the same way for every input order', () => {
    const first = message('a', {
      internal_date_ts: '2026-09-02T10:00:00Z',
      sent_at: '2026-09-02T10:00:05Z',
    });
    const draft = message('b', {
      is_draft: true,
      internal_date_ts: null,
      sent_at: '2026-09-02T10:00:02Z',
    });
    const second = message('c', {
      internal_date_ts: '2026-09-02T10:00:03Z',
      sent_at: '2026-09-02T10:00:01Z',
    });
    for (const order of [
      [first, draft, second],
      [second, first, draft],
      [draft, second, first],
      [second, draft, first],
    ]) {
      expect(
        selectThreadMessages(thread(order)).messages.map((m) => m.db_id)
      ).toEqual(['a', 'b', 'c']);
    }
  });
  it('downloads the newest sent or received message, never a draft or pending send', () => {
    const received = message('received', {
      provider_id: 'p-received',
      internal_date_ts: '2026-09-01T00:00:00Z',
    });
    const sent = message('sent', {
      provider_id: 'p-sent',
      internal_date_ts: '2026-09-02T00:00:00Z',
    });
    const pending = message('pending', {
      provider_id: null,
      internal_date_ts: '2026-09-03T00:00:00Z',
    });
    const draft = message('draft', {
      is_draft: true,
      provider_id: 'p-draft',
      internal_date_ts: '2026-09-04T00:00:00Z',
    });
    expect(
      selectEmlMessage(thread([draft, pending, sent, received]))?.db_id
    ).toBe('sent');
    expect(selectEmlMessage(thread([draft]))).toBeUndefined();
  });
  it('downloads the newest message when timestamps are missing or mixed', () => {
    const received = message('received', {
      provider_id: 'p-received',
      internal_date_ts: '2026-09-02T00:00:00Z',
    });
    const sent = message('sent', {
      provider_id: 'p-sent',
      internal_date_ts: null,
      sent_at: '2026-09-03T00:00:00Z',
    });
    const synced = message('synced', {
      provider_id: 'p-synced',
      internal_date_ts: null,
      created_at: '2026-09-01T00:00:00Z',
    });
    for (const order of [
      [received, sent, synced],
      [sent, synced, received],
      [synced, received, sent],
    ]) {
      expect(selectEmlMessage(thread(order))?.db_id).toBe('sent');
    }
  });
});

const html = (value: string) => ({
  body_html_sanitized: btoa(value),
  body_text: null,
  snippet: null,
});

it('previews what the reply says, not the thread it quotes', () => {
  expect(
    draftPreviewText(
      html(
        '<div><span>Sounds good,</span></div><div><span>see you then</span></div>' +
          '<div class="macro_quote gmail_quote">On Oct 11, Jonas wrote: the old message</div>'
      )
    )
  ).toBe('Sounds good, see you then');
});

it('falls back to plain text for drafts saved without HTML', () => {
  expect(
    draftPreviewText({
      body_html_sanitized: null,
      body_text: 'Offline\n  reply',
      snippet: null,
    })
  ).toBe('Offline reply');
});

import { createMemo, createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { OutgoingEmail } from '../../email-compose/context/compose-capabilities';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { selectThreadMessages } from '../core/thread-messages';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { createOptimisticThreadSend } from './optimistic-send';

afterEach(() => vi.useRealTimers());

const outgoing: OutgoingEmail = {
  sendAttemptId: 'attempt',
  messageIds: ['draft'],
  threadIds: ['thread'],
  inboxId: 'inbox',
  delivered: false,
  message: {
    subject: 'Final subject',
    body_text: 'café',
    body_html_sanitized: '<p>café</p>',
    to: [{ email: 'recipient@example.com' }],
    cc: [],
    bcc: [],
  },
};

function setup() {
  return createRoot((dispose) => {
    const draft = message('draft', {
      is_draft: true,
      body_text: 'Older body',
      body_replyless: 'Older reply',
      labels: [{ provider_label_id: 'DRAFT' }],
      attachments_draft: [
        {
          id: 'file',
          s3_key: 'file',
          file_name: 'Notes.txt',
          content_type: 'text/plain',
          size: 20,
        },
      ],
    });
    const [snapshot, setSnapshot] = createSignal(
      thread([message('received'), draft])
    );
    const [sends, setSends] = createSignal<OutgoingEmail[]>([]);
    const refresh = vi.fn(async () => {});
    const compose = createComposeContext();
    compose.delivery.outgoing = sends;
    const source = createOptimisticThreadSend(
      createThreadContext({ thread: snapshot, refresh }).source,
      compose
    );
    return { source, snapshot, setSnapshot, setSends, refresh, dispose };
  });
}

it('shows an approved send in place of its draft until the thread read shows it', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    expect(
      state.source.thread()?.messages.map((message) => message.db_id)
    ).toEqual(['received', 'draft']);
    expect(state.source.thread()?.messages[1]).toMatchObject({
      is_draft: false,
      subject: 'Final subject',
      body_text: 'café',
      body_html_sanitized: '<p>café</p>',
      body_replyless: null,
      from: { email: 'me@example.com' },
      to: [{ email: 'recipient@example.com' }],
      labels: [],
      attachments_draft: [{ id: 'file' }],
      sent_at: expect.any(String),
    });
    // The projection never changes the underlying draft snapshot.
    expect(state.snapshot().messages[1].is_draft).toBe(true);
    state.setSnapshot(
      thread([
        message('received'),
        message('draft', { body_text: 'Server body' }),
      ])
    );
    expect(
      state.source.thread()?.messages.map((message) => message.body_text)
    ).toEqual([undefined, 'Server body']);
    // A later deletion must not resurrect the confirmed send.
    state.setSnapshot(thread([message('received')]));
    expect(state.source.thread()?.messages).toHaveLength(1);
  } finally {
    state.dispose();
  }
});

it('shows a send from a new thread that the read has no draft for', () => {
  const state = setup();
  try {
    state.setSnapshot(thread([]));
    state.setSends([outgoing]);
    expect(state.source.thread()?.messages).toMatchObject([
      { db_id: 'draft', thread_db_id: 'thread', is_draft: false },
    ]);
  } finally {
    state.dispose();
  }
});

it('returns the draft and reads the thread again when the send is cancelled or fails', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    expect(state.source.thread()?.messages[1].is_draft).toBe(false);
    state.setSends([]);
    expect(state.source.thread()?.messages[1]).toMatchObject({
      is_draft: true,
      body_text: 'Older body',
    });
    // Admission already made the server's copy a sent message.
    expect(state.refresh).toHaveBeenCalledOnce();
  } finally {
    state.dispose();
  }
});

it('keeps a delivered send after it leaves the outbox and reads the thread once', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    expect(state.refresh).not.toHaveBeenCalled();
    state.setSends([{ ...outgoing, delivered: true }]);
    expect(state.refresh).toHaveBeenCalledOnce();
    state.setSends([]);
    expect(state.source.thread()?.messages[1].is_draft).toBe(false);
    expect(state.refresh).toHaveBeenCalledOnce();
  } finally {
    state.dispose();
  }
});

it('keeps one sent reply when the outbox lists it delivered under the server id just before dropping it, until a read shows that copy', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    // A send that left the queue before this page read it delivered is listed
    // once more as delivered, under the server's id, then dropped.
    state.setSends([
      { ...outgoing, delivered: true, messageIds: ['draft', 'server-copy'] },
    ]);
    state.setSends([]);
    expect(state.refresh).toHaveBeenCalledOnce();
    expect(state.source.thread()?.messages[1]).toMatchObject({
      db_id: 'draft',
      is_draft: false,
    });
    state.setSnapshot(
      thread([
        message('received'),
        message('server-copy', { body_text: 'Server body' }),
      ])
    );
    expect(
      state.source.thread()?.messages.map((message) => message.db_id)
    ).toEqual(['received', 'server-copy']);
  } finally {
    state.dispose();
  }
});

it('reads the thread again when a send the read already shows is undone', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    // The read caught up after admission, so nothing is projected.
    state.setSnapshot(
      thread([message('received'), message('draft', { body_text: 'Sent' })])
    );
    expect(state.source.thread()).toBe(state.snapshot());
    state.setSends([]);
    expect(state.refresh).toHaveBeenCalledOnce();
  } finally {
    state.dispose();
  }
});

it('adopts the server identity without duplicating the sent message', () => {
  const state = setup();
  try {
    state.setSends([{ ...outgoing, messageIds: ['draft', 'server-message'] }]);
    state.setSnapshot(
      thread([
        message('received'),
        message('server-message', { body_text: 'Confirmed' }),
      ])
    );
    expect(state.source.thread()?.messages).toHaveLength(2);
    expect(state.source.thread()?.messages[1].body_text).toBe('Confirmed');
  } finally {
    state.dispose();
  }
});

it('keeps approved sends scoped to their thread when the source navigates', () => {
  const state = setup();
  try {
    state.setSends([outgoing]);
    state.setSnapshot(thread([message('other')], { db_id: 'other-thread' }));
    expect(
      state.source.thread()?.messages.map((message) => message.db_id)
    ).toEqual(['other']);
  } finally {
    state.dispose();
  }
});

it("keeps each send's ids together after the server's id arrives and it leaves the outbox", () => {
  const state = setup();
  try {
    const other = {
      ...outgoing,
      sendAttemptId: 'other',
      messageIds: ['other-draft'],
    };
    state.setSends([outgoing, other]);
    expect(state.source.sends?.()).toEqual([['draft'], ['other-draft']]);

    state.setSends([{ ...outgoing, messageIds: ['draft', 'server'] }, other]);
    const grouped = state.source.sends?.();
    expect(grouped).toEqual([['draft', 'server'], ['other-draft']]);

    // An outbox update that adds no id, then delivery, keep what was sent.
    state.setSends([
      { ...outgoing, messageIds: ['draft', 'server'], delivered: true },
      other,
    ]);
    expect(state.source.sends?.()).toBe(grouped);
    state.setSends([]);
    expect(state.source.sends?.()).toBe(grouped);
  } finally {
    state.dispose();
  }
});

const SEND = Date.parse('2026-12-01T12:00:00Z');
/** The time `seconds` after the first reply's Send. */
const at = (seconds: number) => new Date(SEND + seconds * 1000).toISOString();

/** The server's copy of a reply it accepted, before delivery. */
function inUndoWindow(id: string, acceptedAt: number, goesOutAt: number) {
  return message(id, {
    from: { email: 'me@example.com' },
    internal_date_ts: undefined,
    sent_at: at(acceptedAt),
    scheduled_send_time: at(goesOutAt),
  });
}

/** The server's copy of a delivered reply. */
function delivered(id: string, deliveredAt: number) {
  return message(id, {
    from: { email: 'me@example.com' },
    internal_date_ts: at(deliveredAt),
    sent_at: at(deliveredAt),
  });
}

function order(state: ReturnType<typeof setup>) {
  const current = state.source.thread();
  return current
    ? selectThreadMessages(current).filtered.map((shown) => shown.db_id)
    : [];
}

it('keeps two replies sent 5 s apart in send order through both deliveries', () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const first = { ...outgoing, messageIds: ['draft', 'first'] };
    const second: OutgoingEmail = {
      ...outgoing,
      sendAttemptId: 'second-attempt',
      messageIds: ['second-draft'],
    };
    const read = (...messages: EmailMessage[]) =>
      state.setSnapshot(thread([received, ...messages]));

    vi.setSystemTime(SEND);
    state.setSends([outgoing]);
    state.setSends([{ ...first, sendTime: at(10.3) }]);
    read(inUndoWindow('first', 0.3, 10.3));
    expect(order(state)).toEqual(['received', 'first']);

    vi.setSystemTime(SEND + 5000);
    const accepted = { ...first, sendTime: at(10.3) };
    state.setSends([accepted, second]);
    expect(order(state)).toEqual(['received', 'first', 'second-draft']);

    const secondAccepted = {
      ...second,
      messageIds: ['second-draft', 'second'],
      sendTime: at(15.3),
    };
    state.setSends([accepted, secondAccepted]);
    expect(order(state)).toEqual(['received', 'first', 'second-draft']);

    // The first is delivered while the second is still in its undo window.
    state.setSends([{ ...accepted, delivered: true }, secondAccepted]);
    read(delivered('first', 11));
    expect(order(state)).toEqual(['received', 'first', 'second-draft']);

    read(delivered('first', 11), inUndoWindow('second', 5.3, 15.3));
    expect(order(state)).toEqual(['received', 'first', 'second']);

    read(delivered('first', 11), delivered('second', 16));
    expect(order(state)).toEqual(['received', 'first', 'second']);
  } finally {
    state.dispose();
  }
});

it("sorts mail that arrives during a reply's undo window before the reply, which stays there once delivered", () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const incoming = message('incoming', { internal_date_ts: at(3) });
    const accepted = {
      ...outgoing,
      messageIds: ['draft', 'reply'],
      sendTime: at(10.3),
    };

    vi.setSystemTime(SEND);
    state.setSends([outgoing]);
    state.setSends([accepted]);
    expect(order(state)).toEqual(['received', 'draft']);

    // The read that brings the new mail still shows the reply's draft.
    state.setSnapshot(
      thread([received, incoming, message('draft', { is_draft: true })])
    );
    expect(order(state)).toEqual(['received', 'incoming', 'draft']);

    state.setSnapshot(
      thread([received, incoming, inUndoWindow('reply', 0.3, 10.3)])
    );
    expect(order(state)).toEqual(['received', 'incoming', 'reply']);

    state.setSnapshot(thread([received, incoming, delivered('reply', 11)]));
    expect(order(state)).toEqual(['received', 'incoming', 'reply']);
  } finally {
    state.dispose();
  }
});

it('sorts a send the server has not accepted after everything the thread shows', () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    vi.setSystemTime(SEND);
    state.setSnapshot(
      thread([message('received'), inUndoWindow('earlier', -3, 7)])
    );
    state.setSends([outgoing]);
    expect(order(state)).toEqual(['received', 'earlier', 'draft']);
  } finally {
    state.dispose();
  }
});

it('sorts a new send after an earlier one that was delivered before the read shows it, even on a clock behind the server', () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const first = {
      ...outgoing,
      messageIds: ['draft', 'first'],
      sendTime: at(10.3),
    };
    vi.setSystemTime(SEND);
    state.setSends([first]);
    state.setSends([{ ...first, delivered: true }]);
    // The first left the outbox; the read still shows its draft.
    state.setSends([]);
    vi.setSystemTime(SEND + 9000);
    state.setSends([
      {
        ...outgoing,
        sendAttemptId: 'second-attempt',
        messageIds: ['second-draft'],
      },
    ]);
    expect(order(state)).toEqual(['received', 'draft', 'second-draft']);
  } finally {
    state.dispose();
  }
});

it("keeps one card for a reply when a read shows the server's copy before the outbox names it", () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const reply = {
      ...outgoing,
      message: { ...outgoing.message, replying_to_id: 'received' },
    };
    const held = (id: string, overrides: Partial<EmailMessage> = {}) => ({
      ...inUndoWindow(id, 0.3, 10.3),
      replying_to_id: 'received',
      ...overrides,
    });

    vi.setSystemTime(SEND);
    state.setSends([reply]);
    vi.setSystemTime(SEND + 300);
    state.setSnapshot(thread([received, held('server')]));
    expect(order(state)).toEqual(['received', 'draft']);

    // Another inbox's copy, or one answering another message, is not this send.
    state.setSnapshot(
      thread([
        received,
        held('server'),
        held('other-inbox', { link_id: 'other' }),
        held('other-reply', { replying_to_id: 'other' }),
      ])
    );
    expect(order(state)).toEqual([
      'received',
      'other-inbox',
      'other-reply',
      'draft',
    ]);

    state.setSends([
      { ...reply, messageIds: ['draft', 'server'], sendTime: at(10.3) },
    ]);
    state.setSnapshot(thread([received, held('server')]));
    expect(order(state)).toEqual(['received', 'server']);
  } finally {
    state.dispose();
  }
});

it('keeps one card each for two replies whose server copies a read lists before the outbox names them', () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const first = {
      ...outgoing,
      message: { ...outgoing.message, replying_to_id: 'received' },
    };
    const second = {
      ...first,
      sendAttemptId: 'second-attempt',
      messageIds: ['second-draft'],
    };
    const held = (id: string, goesOutAt: number) => ({
      ...inUndoWindow(id, goesOutAt - 10, goesOutAt),
      replying_to_id: 'received',
    });

    vi.setSystemTime(SEND);
    state.setSends([first]);
    state.setSnapshot(thread([received, held('first', 10.3)]));
    expect(order(state)).toEqual(['received', 'draft']);

    // The second reply is shown after the read listed the first's copy.
    vi.setSystemTime(SEND + 5000);
    state.setSends([first, second]);
    state.setSnapshot(
      thread([received, held('second', 15.3), held('first', 10.3)])
    );
    expect(order(state)).toEqual(['received', 'draft', 'second-draft']);
  } finally {
    state.dispose();
  }
});

it("shows the server's copy of a held reply once it reports a problem with the send", () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const accepted = {
      ...outgoing,
      messageIds: ['draft', 'reply'],
      sendTime: at(10.3),
    };
    const held = inUndoWindow('reply', 0.3, 10.3);

    vi.setSystemTime(SEND);
    state.setSends([accepted]);
    state.setSnapshot(thread([received, held]));
    expect(state.source.thread()).not.toBe(state.snapshot());

    state.setSnapshot(
      thread([
        received,
        {
          ...held,
          operation: {
            state: 'UNCERTAIN',
            issue: 'SEND_UNKNOWN',
            revision: '1',
          },
        },
      ])
    );
    expect(state.source.thread()).toBe(state.snapshot());
  } finally {
    state.dispose();
  }
});

it("keeps a held reply's card, and the server's operation on it, while the outbox lists the same send again", () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  const view = createRoot((dispose) => {
    // The thread view reads the messages through a memo, as this does.
    const messages = createMemo(() => state.source.thread()?.messages);
    return { messages, dispose };
  });
  try {
    const received = message('received');
    const accepted = {
      ...outgoing,
      messageIds: ['draft', 'reply'],
      sendTime: at(10.3),
    };
    const operation = { state: 'PENDING' as const, revision: '1' };
    const sentReply = () =>
      view.messages()?.find(({ db_id }) => db_id === 'reply');

    vi.setSystemTime(SEND);
    state.setSends([accepted]);
    state.setSnapshot(
      thread([received, { ...inUndoWindow('reply', 0.3, 10.3), operation }])
    );
    const shown = sentReply();
    expect(shown).toMatchObject({ internal_date_ts: at(0), operation });

    state.setSends([
      {
        ...accepted,
        messageIds: [...accepted.messageIds],
        message: { ...accepted.message },
      },
    ]);
    expect(sentReply()).toBe(shown);
  } finally {
    view.dispose();
    state.dispose();
  }
});

it('keeps the time a reply was sent until the read shows it delivered', () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const accepted = {
      ...outgoing,
      messageIds: ['draft', 'reply'],
      sendTime: at(10.3),
    };
    const sentReply = () =>
      state.source.thread()?.messages.find(({ db_id }) => db_id === 'reply');

    vi.setSystemTime(SEND);
    state.setSends([outgoing]);
    state.setSends([accepted]);
    state.setSnapshot(thread([received, inUndoWindow('reply', 0.3, 10.3)]));
    expect(sentReply()).toMatchObject({ internal_date_ts: at(0) });

    // Delivered and gone from the outbox, while a read still shows it held.
    state.setSends([{ ...accepted, delivered: true }]);
    state.setSends([]);
    expect(sentReply()).toMatchObject({ internal_date_ts: at(0) });

    state.setSnapshot(thread([received, delivered('reply', 11)]));
    expect(state.source.thread()).toBe(state.snapshot());
    expect(sentReply()).toMatchObject({ internal_date_ts: at(11) });
  } finally {
    state.dispose();
  }
});

it("leaves a scheduled reply's copy as the read shows it while a reply to the same message sends", () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const state = setup();
  try {
    const received = message('received');
    const reply = {
      ...outgoing,
      message: { ...outgoing.message, replying_to_id: 'received' },
    };
    // The server keeps a scheduled reply a draft until its time, then holds
    // it undated until delivery.
    const scheduled = (id: string, overrides: Partial<EmailMessage>) =>
      message(id, {
        from: { email: 'me@example.com' },
        replying_to_id: 'received',
        internal_date_ts: undefined,
        ...overrides,
      });
    const ids = () =>
      state.source.thread()?.messages.map((shown) => shown.db_id);

    vi.setSystemTime(SEND);
    state.setSnapshot(
      thread([
        received,
        scheduled('due', {
          is_draft: true,
          scheduled_send_time: at(1),
          scheduled_send_status: 'pending',
        }),
      ])
    );
    // Nothing of this device's stands in for a scheduled reply.
    expect(state.source.thread()).toBe(state.snapshot());

    state.setSends([reply]);
    expect(ids()).toEqual(['received', 'due', 'draft']);

    // It goes out at its time, and another is scheduled meanwhile, while
    // this reply still waits for the outbox's answer.
    vi.setSystemTime(SEND + 1500);
    state.setSnapshot(
      thread([
        received,
        scheduled('due', {
          scheduled_send_time: at(1),
          scheduled_send_status: 'sending',
        }),
        scheduled('later', {
          is_draft: true,
          scheduled_send_time: at(3 * 60 * 60),
          scheduled_send_status: 'pending',
        }),
      ])
    );
    expect(ids()).toEqual(['received', 'due', 'later', 'draft']);
    expect(state.source.thread()?.messages.slice(0, 3)).toEqual(
      state.snapshot().messages
    );
    expect(state.source.thread()?.messages[3]).toMatchObject({
      internal_date_ts: at(0),
    });
  } finally {
    state.dispose();
  }
});
